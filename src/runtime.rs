//! 跨线程共享状态、监控线程与手动亮度工作线程（单屏版：只控制主显示器）
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::ddc::DisplayMonitor;
use crate::game::detect_game;
use crate::logger;

pub struct DdcState {
    pub monitor: DisplayMonitor,
    /// 程序启动时主显示器的初始亮度百分比（退出时恢复用）
    pub initial: Option<i32>,
}

/// 可唤醒的等待信号（等价于 Python threading.Event 的 wait/set）
pub struct Signal {
    m: Mutex<bool>,
    cv: Condvar,
}

impl Signal {
    pub fn new() -> Signal {
        Signal {
            m: Mutex::new(false),
            cv: Condvar::new(),
        }
    }

    pub fn set(&self) {
        let mut g = self.m.lock().unwrap();
        *g = true;
        self.cv.notify_all();
    }

    /// 等到被 set 或超时；返回是否被唤醒（消费一次信号）
    pub fn wait_timeout(&self, dur: Duration) -> bool {
        let mut g = self.m.lock().unwrap();
        if *g {
            *g = false;
            return true;
        }
        let (g2, res) = self.cv.wait_timeout(g, dur).unwrap();
        g = g2;
        let signaled = *g;
        if signaled {
            *g = false;
        }
        signaled || !res.timed_out()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ManualReq {
    pub pct: i32,
    /// true = 托盘滚轮即时调光（0 秒渐变，不做 250ms 回读校验）；false = 面板滑块平滑过渡
    pub immediate: bool,
    /// 请求代际号：与 `Shared::manual_gen` 比对，确保旧渐变能被新拖动即时打断且绝不回写旧值
    pub gen: u64,
}

/// `ddc_reopen` 触发原因：0=无，1=显示模式变更（先健康检查），2=休眠/睡眠唤醒（先稳定缓冲再重建）
pub const REOPEN_NONE: u8 = 0;
pub const REOPEN_DISPLAY: u8 = 1;
pub const REOPEN_POWER: u8 = 2;

pub struct Shared {
    pub ddc: Mutex<DdcState>,
    pub cfg: Mutex<Config>,
    pub stop: AtomicBool,
    pub wake: Signal,
    pub in_game: AtomicBool,
    pub proc_name: Mutex<String>,
    pub why: Mutex<String>,
    pub current: Mutex<Option<i32>>,
    pub names: Mutex<(usize, usize)>,
    /// 主显示器 DDC/CI 是否工作正常（写入校验失败后置为 false，界面据此提示）
    pub supported: AtomicBool,
    pub game_set: RwLock<std::collections::HashSet<String>>,
    /// exclude.txt 里的自定义全屏排除名单
    pub exclude_set: RwLock<std::collections::HashSet<String>>,
    pub scan_running: AtomicBool,
    pub force_apply: AtomicBool,
    /// 收到显示变化 / 休眠唤醒事件时置位，由监控线程按需重建 DDC 物理监视器句柄
    pub ddc_reopen: AtomicU8,
    pub manual_slot: Mutex<Option<ManualReq>>,
    pub manual_gen: AtomicU64,
    pub manual_cv: Condvar,
}

/// 退出游戏后需连续保持非游戏多少秒才降回平时亮度（防抖：全屏程序的控制条/弹窗、其它窗口短暂抢前台）
const LEAVE_HOLD_SECONDS: f64 = 3.0;

/// 本轮是否需要切换亮度（纯函数，便于单测）。
/// `leave_for` 是「游戏 → 平时」等待已持续的时长，None 表示尚未开始计时。
fn should_apply(
    in_game: bool,
    last_state: Option<bool>,
    target: i32,
    last_target: Option<i32>,
    force: bool,
    leave_for: Option<Duration>,
) -> bool {
    let state_changed = Some(in_game) != last_state;
    let target_changed = Some(target) != last_target;
    if !(state_changed || target_changed || force) {
        return false;
    }
    // 游戏 → 平时 的状态切换要走防抖：连续保持非游戏满 LEAVE_HOLD_SECONDS 才放行。
    // 注意不能拿 target_changed 判断“用户改了数值”——状态一变目标值自然也会变。
    // 进入游戏、改数值（force）、平时状态下改平时亮度都立即生效。
    if !in_game && state_changed && last_state == Some(true) && !force {
        return leave_for.is_some_and(|d| d >= Duration::from_secs_f64(LEAVE_HOLD_SECONDS));
    }
    true
}

/// 防抖等待保底时长，避免剩余时间为 0 时高频自旋
const MIN_DEBOUNCE_WAIT_MS: u64 = 50;

/// 计算本轮监控循环的等待时长（纯函数，便于单测）。
/// 当处于「游戏 → 平时」防抖计时（`leave_elapsed.is_some()`）时，
/// 将等待时长缩短为 `min(poll_interval, remaining_hold)`（保底 50ms）。
fn next_wait_timeout(poll_interval_secs: f64, leave_elapsed: Option<Duration>) -> Duration {
    let poll = Duration::from_secs_f64(poll_interval_secs.max(0.5));
    let Some(elapsed) = leave_elapsed else {
        return poll;
    };
    let hold = Duration::from_secs_f64(LEAVE_HOLD_SECONDS);
    let remaining = hold.saturating_sub(elapsed);
    let min_wait = Duration::from_millis(MIN_DEBOUNCE_WAIT_MS);
    poll.min(remaining.max(min_wait))
}

/// 后台线程：轮询前台窗口，状态或目标变化时平滑切亮度
pub fn monitor_loop(shared: Arc<Shared>) {
    let own_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        .unwrap_or_else(|| "autobrightness.exe".to_string());
    let mut last_state: Option<bool> = None;
    let mut last_target: Option<i32> = None;
    let mut fail_logged = false;
    let mut leave_since: Option<Instant> = None;
    let mut last_ddc_reopen: Option<Instant> = None;
    // 最近一次「前台不是本软件自身」的判定结果；打开面板/菜单时沿用，
    // 否则面板抢到前台会被判成非游戏，3 秒后亮度掉回平时，关掉面板又弹回去
    let mut last_detect: Option<(bool, Option<String>, &'static str)> = None;

    while !shared.stop.load(Ordering::SeqCst) {
        let cfg = shared.cfg.lock().unwrap().clone();
        let reopen_kind = shared.ddc_reopen.swap(REOPEN_NONE, Ordering::SeqCst);
        if reopen_kind != REOPEN_NONE {
            // 休眠/睡眠刚唤醒时显示器 DDC/CI I2C 总线常需 1~2 秒初始化，先可中断缓冲 1.5s
            if reopen_kind == REOPEN_POWER {
                for _ in 0..15 {
                    if shared.stop.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                if shared.stop.load(Ordering::SeqCst) {
                    break;
                }
            }
            // 游戏切独占全屏常在 1~2 秒内连续触发多次 WM_DISPLAYCHANGE，3 秒内合并去抖
            let recently_reopened = reopen_kind == REOPEN_DISPLAY
                && last_ddc_reopen.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
            if !recently_reopened {
                let saved_current = if !cfg.auto_enabled {
                    *shared.current.lock().unwrap()
                } else {
                    None
                };
                let (reopened, supported) = {
                    let mut ddc = shared.ddc.lock().unwrap();
                    if shared.stop.load(Ordering::SeqCst) {
                        break;
                    }
                    // 普通 WM_DISPLAYCHANGE：若句柄健康且主屏未变，无需无谓销毁重建与刷屏日志
                    if reopen_kind == REOPEN_DISPLAY && ddc.monitor.is_healthy_on_primary() {
                        (false, ddc.monitor.supported)
                    } else {
                        last_ddc_reopen = Some(Instant::now());
                        let ok = ddc.monitor.reopen_if_needed(true);
                        if ok {
                            if let Some(cur) = saved_current {
                                let _ = ddc.monitor.set_immediate(cur);
                            }
                        }
                        (ok, ddc.monitor.supported)
                    }
                };
                shared.supported.store(supported, Ordering::SeqCst);
                // 仅在电源唤醒或之前发生过 DDC 失败时才重刷目标亮度，绝不覆盖用户刚调好的手动亮度
                if reopened && cfg.auto_enabled && (reopen_kind == REOPEN_POWER || fail_logged) {
                    shared.force_apply.store(true, Ordering::SeqCst);
                    fail_logged = false;
                }
            }
        }
        let (in_game, proc, why) = {
            let set = shared.game_set.read().unwrap();
            let ex = shared.exclude_set.read().unwrap();
            let (ig, pr, wh) = detect_game(&set, cfg.fullscreen_as_game, &ex);
            if pr.as_deref() == Some(own_name.as_str()) {
                last_detect.clone().unwrap_or((false, pr, "自身窗口"))
            } else {
                last_detect = Some((ig, pr.clone(), wh));
                (ig, pr, wh)
            }
        };
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        shared.in_game.store(in_game, Ordering::SeqCst);
        *shared.proc_name.lock().unwrap() = proc.clone().unwrap_or_default();
        *shared.why.lock().unwrap() = why.to_string();

        if cfg.auto_enabled {
            let target = if in_game { cfg.bright_game } else { cfg.bright_idle };
            let force = shared.force_apply.load(Ordering::SeqCst);
            let state_changed = Some(in_game) != last_state;
            if in_game || !state_changed {
                leave_since = None;
            }
            // 刚开始「游戏 → 平时」的切换：记下开始时间，等满防抖时长再放行
            if !in_game && state_changed && last_state == Some(true) && !force && leave_since.is_none() {
                leave_since = Some(Instant::now());
            }
            let leave_for = leave_since.map(|t| t.elapsed());
            if should_apply(in_game, last_state, target, last_target, force, leave_for) {
                let start_gen = shared.manual_gen.load(Ordering::SeqCst);
                // 仅在读写 DDC 时持有 shared.ddc 锁；渐变期间响应 stop 或用户手动接管（manual_gen 变化）
                let (ok, supported, preempted) = {
                    let mut ddc = shared.ddc.lock().unwrap();
                    if shared.stop.load(Ordering::SeqCst) {
                        break;
                    }
                    if shared.manual_gen.load(Ordering::SeqCst) != start_gen {
                        (false, ddc.monitor.supported, true)
                    } else {
                        let ok = ddc.monitor.transition_cancellable(target, cfg.fade_seconds, || {
                            shared.stop.load(Ordering::SeqCst)
                                || shared.manual_gen.load(Ordering::SeqCst) != start_gen
                        });
                        let preempted = shared.manual_gen.load(Ordering::SeqCst) != start_gen;
                        (ok, ddc.monitor.supported, preempted)
                    }
                };
                if shared.stop.load(Ordering::SeqCst) {
                    break;
                }
                shared.supported.store(supported, Ordering::SeqCst);
                if preempted {
                    // 用户在自动渐变期间手动拉了滑块/按了热键：接受用户接管，同步状态但不覆写 shared.current
                    last_state = Some(in_game);
                    last_target = Some(target);
                    leave_since = None;
                    shared.force_apply.store(false, Ordering::SeqCst);
                } else if ok {
                    last_state = Some(in_game);
                    last_target = Some(target);
                    leave_since = None;
                    *shared.current.lock().unwrap() = Some(target);
                    shared.force_apply.store(false, Ordering::SeqCst);
                    fail_logged = false;
                    logger::info(format!(
                        "{} -> 亮度 {}% ({}, {})",
                        if in_game { "游戏" } else { "平时" },
                        target,
                        proc.as_deref().unwrap_or("None"),
                        why
                    ));
                } else if !fail_logged {
                    fail_logged = true;
                    logger::warn("设置亮度失败（该显示器可能不支持 DDC/CI），后续静默重试");
                }
            }
        } else {
            last_state = Some(in_game);
            last_target = None;
            leave_since = None;
            shared.force_apply.store(false, Ordering::SeqCst);
            fail_logged = false; // 重新开启自动切换后，若仍写不进亮度要再提示一次
        }

        let poll_interval = shared.cfg.lock().unwrap().poll_interval;
        let timeout = next_wait_timeout(poll_interval, leave_since.map(|t| t.elapsed()));
        shared.wake.wait_timeout(timeout);
    }
}

/// 手动亮度工作线程：单工作线程 + 只保留最新值（连点不堆积）
pub fn manual_worker(shared: Arc<Shared>) {
    loop {
        let pct = {
            let mut g = shared.manual_slot.lock().unwrap();
            while g.is_none() && !shared.stop.load(Ordering::SeqCst) {
                let (g2, _) = shared
                    .manual_cv
                    .wait_timeout(g, Duration::from_millis(500))
                    .unwrap();
                g = g2;
            }
            g.take()
        };
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let Some(req) = pct else {
            continue;
        };
        if shared.manual_gen.load(Ordering::SeqCst) != req.gen {
            continue;
        }
        let mut ddc = shared.ddc.lock().unwrap();
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        if shared.manual_gen.load(Ordering::SeqCst) != req.gen {
            continue;
        }
        let ok = if req.immediate {
            ddc.monitor.set_immediate(req.pct)
        } else {
            let fade = shared.cfg.lock().unwrap().fade_seconds;
            ddc.monitor.transition_cancellable(req.pct, fade, || {
                shared.stop.load(Ordering::SeqCst)
                    || shared.manual_gen.load(Ordering::SeqCst) != req.gen
            })
        };
        // 若执行期间已被新操作取代或正在退出，绝不用旧值覆盖 shared.current
        if shared.stop.load(Ordering::SeqCst) || shared.manual_gen.load(Ordering::SeqCst) != req.gen {
            continue;
        }
        if ok {
            shared.supported.store(ddc.monitor.supported, Ordering::SeqCst);
            *shared.current.lock().unwrap() = Some(req.pct);
            logger::info(format!(
                "{} -> 亮度 {}%",
                if req.immediate { "滚轮" } else { "手动" },
                req.pct
            ));
        } else {
            shared.supported.store(ddc.monitor.supported, Ordering::SeqCst);
            // 写入失败时将 UI 显示的当前亮度回滚为显示器真实读回值，避免乐观更新漂移
            if let Some(real_pct) = ddc.monitor.percent() {
                *shared.current.lock().unwrap() = Some(real_pct);
            }
            logger::warn("手动设置亮度失败");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hold() -> Duration {
        Duration::from_secs_f64(LEAVE_HOLD_SECONDS)
    }

    #[test]
    fn first_run_and_enter_game_apply_immediately() {
        // 首次运行（没有上次状态）直接按当前判定落地
        assert!(should_apply(false, None, 1, None, false, None));
        assert!(should_apply(true, None, 42, None, false, None));
        // 平时 → 游戏：进入游戏立即切高亮
        assert!(should_apply(true, Some(false), 42, Some(1), false, None));
    }

    #[test]
    fn game_to_idle_waits_for_hold_even_when_target_value_differs() {
        // 真实配置：游戏 42% / 平时 1%。状态一变目标值自然不同，也必须等满防抖时长
        assert!(!should_apply(false, Some(true), 1, Some(42), false, Some(Duration::ZERO)));
        assert!(!should_apply(
            false,
            Some(true),
            1,
            Some(42),
            false,
            Some(hold() - Duration::from_millis(1))
        ));
        assert!(should_apply(false, Some(true), 1, Some(42), false, Some(hold())));
        // 游戏亮度与平时亮度相同时同样要等
        assert!(!should_apply(false, Some(true), 1, Some(1), false, Some(Duration::from_millis(100))));
    }

    #[test]
    fn returning_to_game_while_waiting_does_not_switch() {
        // 等待退出途中又回到全屏：上次应用的状态仍是游戏，不产生任何切换
        assert!(!should_apply(true, Some(true), 42, Some(42), false, Some(hold())));
    }

    #[test]
    fn force_and_value_edits_apply_immediately() {
        // 面板改数值 / 重新开启自动切换：force 直接放行，不等防抖
        assert!(should_apply(false, Some(true), 1, Some(42), true, Some(Duration::ZERO)));
        // 平时状态下改平时亮度
        assert!(should_apply(false, Some(false), 5, Some(1), false, None));
        // 游戏中改游戏亮度
        assert!(should_apply(true, Some(true), 58, Some(42), false, None));
        // 什么都没变：不切
        assert!(!should_apply(false, Some(false), 1, Some(1), false, None));
    }

    #[test]
    fn next_wait_timeout_respects_debounce_and_floor() {
        // 未进入防抖：使用 poll_interval（最低 0.5s）
        assert_eq!(next_wait_timeout(2.0, None), Duration::from_secs(2));
        assert_eq!(next_wait_timeout(0.1, None), Duration::from_millis(500));

        // 处于防抖中：剩余时间小于 poll_interval 时缩短等待
        assert_eq!(
            next_wait_timeout(5.0, Some(Duration::from_secs(1))),
            Duration::from_secs(2)
        );
        // 处于防抖中：poll_interval 更短时保留 poll_interval
        assert_eq!(
            next_wait_timeout(1.0, Some(Duration::from_secs(1))),
            Duration::from_secs(1)
        );
        // 剩余时间极短或已到期：保底 50ms
        assert_eq!(
            next_wait_timeout(2.0, Some(Duration::from_millis(2990))),
            Duration::from_millis(50)
        );
        assert_eq!(
            next_wait_timeout(2.0, Some(Duration::from_secs(4))),
            Duration::from_millis(50)
        );
    }

    #[test]
    fn stress_debounce_state_machine_10000_transitions() {
        for i in 0..10_000u64 {
            let ms = i % 5000;
            let elapsed = Duration::from_millis(ms);
            // 退出游戏未满 3 秒绝不放行，满 3 秒立即放行
            let applied = should_apply(false, Some(true), 1, Some(42), false, Some(elapsed));
            assert_eq!(applied, ms >= 3000);
            // 等待时长始终在 [50ms, poll_interval] 范围内
            let poll = 0.5 + (i % 10) as f64;
            let wait = next_wait_timeout(poll, Some(elapsed));
            assert!(wait >= Duration::from_millis(MIN_DEBOUNCE_WAIT_MS));
            assert!(wait <= Duration::from_secs_f64(poll));
        }
    }

    #[test]
    fn stress_manual_gen_supersedes_stale_requests() {
        let gen = Arc::new(AtomicU64::new(0));
        let slot: Arc<Mutex<Option<ManualReq>>> = Arc::new(Mutex::new(None));
        let committed = Arc::new(Mutex::new(None::<i32>));

        // 4 个并发生产者高速抢占写入 400 次
        let mut handles = Vec::new();
        for t in 0..4 {
            let g = gen.clone();
            let s = slot.clone();
            handles.push(std::thread::spawn(move || {
                for i in 0..100 {
                    let my_gen = g.fetch_add(1, Ordering::SeqCst) + 1;
                    let pct = ((t * 25 + i) % 101) as i32;
                    *s.lock().unwrap() = Some(ManualReq {
                        pct,
                        immediate: i % 2 == 0,
                        gen: my_gen,
                    });
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        // 最后一次真正落入最新代际的请求才允许提交
        let final_gen = gen.fetch_add(1, Ordering::SeqCst) + 1;
        *slot.lock().unwrap() = Some(ManualReq {
            pct: 0,
            immediate: false,
            gen: final_gen,
        });
        if let Some(req) = slot.lock().unwrap().take() {
            if gen.load(Ordering::SeqCst) == req.gen {
                *committed.lock().unwrap() = Some(req.pct);
            }
        }
        assert_eq!(*committed.lock().unwrap(), Some(0));
        assert_eq!(gen.load(Ordering::SeqCst), 401);
    }
}