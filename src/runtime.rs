//! 跨线程共享状态、监控线程与手动亮度工作线程（单屏版：只控制主显示器）
use std::sync::atomic::{AtomicBool, Ordering};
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
    pub manual_slot: Mutex<Option<i32>>,
    pub manual_cv: Condvar,
}

/// 退出游戏后需连续保持非游戏多少秒才降回平时亮度（防抖：全屏程序的控制条/弹窗、其它窗口短暂抢前台）
const LEAVE_HOLD_SECONDS: f64 = 3.0;

/// 后台线程：轮询前台窗口，状态或目标变化时平滑切亮度
pub fn monitor_loop(shared: Arc<Shared>) {
    let mut last_state: Option<bool> = None;
    let mut last_target: Option<i32> = None;
    let mut fail_logged = false;
    let mut leave_since: Option<Instant> = None;

    while !shared.stop.load(Ordering::SeqCst) {
        {
            let mut ddc = shared.ddc.lock().unwrap();
            if shared.stop.load(Ordering::SeqCst) {
                break;
            }

            let cfg = shared.cfg.lock().unwrap().clone();
            let (in_game, proc, why) = {
                let set = shared.game_set.read().unwrap();
                let ex = shared.exclude_set.read().unwrap();
                detect_game(&set, cfg.fullscreen_as_game, &ex)
            };
            shared.in_game.store(in_game, Ordering::SeqCst);
            *shared.proc_name.lock().unwrap() = proc.clone().unwrap_or_default();
            *shared.why.lock().unwrap() = why.to_string();

            if cfg.auto_enabled {
                let target = if in_game { cfg.bright_game } else { cfg.bright_idle };
                let force = shared.force_apply.load(Ordering::SeqCst);
                let state_changed = Some(in_game) != last_state;
                let target_changed = Some(target) != last_target;
                let mut apply = state_changed || target_changed || force;
                if apply && !in_game && state_changed && !target_changed && !force && last_state == Some(true) {
                    // 游戏 → 平时：先确认非游戏状态连续保持 LEAVE_HOLD_SECONDS 秒，
                    // 避免全屏程序弹出控制条或别的窗口短暂抢前台时亮度掉下去又弹回来
                    let since = *leave_since.get_or_insert_with(Instant::now);
                    apply = since.elapsed().as_secs_f64() >= LEAVE_HOLD_SECONDS;
                }
                if in_game || !state_changed {
                    leave_since = None;
                }
                if apply {
                    let ok = ddc.monitor.transition(target, cfg.fade_seconds);
                    shared.supported.store(ddc.monitor.supported, Ordering::SeqCst);
                    if ok {
                        last_state = Some(in_game);
                        last_target = Some(target);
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
        }
        let timeout = Duration::from_secs_f64(shared.cfg.lock().unwrap().poll_interval.max(0.5));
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
        let Some(pct) = pct else {
            continue;
        };
        let mut ddc = shared.ddc.lock().unwrap();
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let fade = shared.cfg.lock().unwrap().fade_seconds;
        if ddc.monitor.transition(pct, fade) {
            shared.supported.store(ddc.monitor.supported, Ordering::SeqCst);
            *shared.current.lock().unwrap() = Some(pct);
            logger::info(format!("手动 -> 亮度 {}%", pct));
        } else {
            shared.supported.store(ddc.monitor.supported, Ordering::SeqCst);
            logger::warn("手动设置亮度失败");
        }
    }
}