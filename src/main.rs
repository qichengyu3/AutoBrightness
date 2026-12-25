#![cfg_attr(not(test), windows_subsystem = "windows")]

mod config;
mod ddc;
mod game;
mod gui;
mod logger;
mod runtime;
mod win;

use win::con_out;

const HELP: &str = "\
花花自动亮度宝贝 AutoBrightness —— 可爱风的带可视化窗口的显示器亮度管理（只控制系统主显示器）
  · 打游戏时主显示器亮度 = 游戏亮度，平时 = 平时亮度，带平滑渐变
  · 判定：前台窗口进程命中 Steam 游戏 / games.txt 手动名单 /（可选）全屏非排除进程
  · 窗口里可调 平时亮度 / 游戏亮度 / 过渡时长 / 手动亮度 / 启用开关 / 开机自启动
  · 全部控件自绘：点击滑轨任意位置直接跳过去，也可拖动
  · 点窗口 X 会缩到右下角系统托盘继续后台运行；左键点托盘图标重新打开，右键菜单可退出
  · 配置保存在 exe 同目录 config.json，日志写在 auto_brightness.log

命令行（调试用）：
  AutoBrightness.exe              启动窗口
  AutoBrightness.exe --minimized  启动并最小化到任务栏（开机自启用）
  ... --test                      只读自检
  ... --set 30                    手动设亮度 30% 后退出
  ... --dry                       演练：只打印判定，不改亮度";

fn main() {
    install_panic_hook();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        gui::run(false);
        return;
    }
    match args[0].as_str() {
        "--minimized" => gui::run(true),
        // 供 UAC 提权助手调用：登记 / 删除「登录触发」计划任务
        "--task-install" => {
            logger::init();
            match config::task_install() {
                Ok(()) => {
                    logger::info("计划任务 创建成功（登录时触发）");
                    std::process::exit(0);
                }
                Err(e) => {
                    logger::warn(format!("计划任务 创建失败: {}", e));
                    std::process::exit(1);
                }
            }
        }
        "--task-remove" => {
            logger::init();
            match config::task_remove() {
                Ok(()) => {
                    logger::info("计划任务 已删除");
                    std::process::exit(0);
                }
                Err(e) => {
                    logger::warn(format!("计划任务 删除失败: {}", e));
                    std::process::exit(1);
                }
            }
        }
        "--test" => run_test(),
        "--dry" => run_dry(),
        "--set" => {
            if args.len() > 1 {
                match args[1].parse::<i32>() {
                    Ok(n) => run_once_set(n),
                    Err(_) => con_out("用法: --set <0-100>"),
                }
            } else {
                con_out(HELP);
            }
        }
        _ => con_out(HELP),
    }
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        logger::init();
        logger::info(format!("未捕获异常: {}", info));
    }));
}

fn pybool(b: bool) -> &'static str {
    if b {
        "True"
    } else {
        "False"
    }
}

fn cfg_py(cfg: &config::Config) -> String {
    format!(
        "{{'bright_game': {}, 'bright_idle': {}, 'fade_seconds': {:?}, 'poll_interval': {:?}, 'fullscreen_as_game': {}, 'auto_enabled': {}}}",
        cfg.bright_game,
        cfg.bright_idle,
        cfg.fade_seconds,
        cfg.poll_interval,
        pybool(cfg.fullscreen_as_game),
        pybool(cfg.auto_enabled)
    )
}

fn now_hms() -> String {
    let mut st = win::SYSTEMTIME::default();
    unsafe {
        win::GetLocalTime(&mut st);
    }
    format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
}

/// 只读自检
fn run_test() {
    let displays = ddc::enumerate_displays();
    con_out(&format!("检测到显示器 {} 台:", displays.len()));
    for d in &displays {
        let r = d.rect;
        con_out(&format!(
            "  {:<4} {:<14} {}x{}+{}+{}{}",
            d.label,
            d.device,
            r.2 - r.0,
            r.3 - r.1,
            r.0,
            r.1,
            if d.primary { "  [主屏]" } else { "" }
        ));
    }
    let cfg = config::load_config();
    let m = match ddc::DisplayMonitor::new() {
        Ok(m) => m,
        Err(e) => {
            con_out(&format!("初始化显示器失败：{}", e));
            return;
        }
    };
    con_out(&format!(
        "实际控制: {} {} | 物理屏: {}",
        m.label,
        m.device,
        win::fmt_names(&m.names)
    ));
    con_out(&format!(
        "DDC/CI 可用: {} | 当前亮度 (cur, min, max): {} | 百分比: {}",
        pybool(m.supported),
        win::fmt_bright(m.get()),
        win::fmt_opt(m.percent())
    ));
    let (proc, hwnd) = game::foreground_process();
    let fs = if hwnd != 0 {
        pybool(game::is_fullscreen(hwnd)).to_string()
    } else {
        "None".to_string()
    };
    con_out(&format!(
        "前台进程: {} 全屏: {}",
        proc.as_deref().unwrap_or("None"),
        fs
    ));
    let steam = game::scan_steam_exes();
    let manual = game::load_manual_games();
    let exclude = game::load_exclude_list();
    let set = game::merge_game_lists(&steam, &manual, &exclude);
    let mut games: Vec<String> = set.iter().cloned().collect();
    games.sort();
    con_out(&format!(
        "Steam 扫描到 exe 数: {} 手动名单数: {} 额外排除名单: {}",
        steam.len(),
        manual.len(),
        exclude.len()
    ));
    let sample: Vec<String> = games.iter().take(20).map(|g| format!("'{}'", g)).collect();
    con_out(&format!("示例: [{}]", sample.join(", ")));
    let (in_game, proc, why) = game::detect_game(&set, cfg.fullscreen_as_game, &exclude);
    con_out(&format!(
        "当前判定: {} | {} | {}",
        if in_game { "游戏" } else { "非游戏" },
        proc.as_deref().unwrap_or("None"),
        why
    ));
    con_out(&format!(
        "配置: {} | 开机自启: {}",
        cfg_py(&cfg),
        pybool(config::is_autostart())
    ));
}

/// 直接设主显示器亮度 N% 后退出
fn run_once_set(percent: i32) {
    match ddc::DisplayMonitor::new() {
        Ok(mut m) => {
            con_out(&format!(
                "目标: {} {} | 设置前: {}",
                m.label,
                m.device,
                win::fmt_bright(m.get())
            ));
            let ok = m.set(percent);
            con_out(&format!(
                "设置 {} % -> {} | 设置后: {}",
                percent,
                if ok { "成功" } else { "失败" },
                win::fmt_bright(m.get())
            ));
            m.close();
        }
        Err(e) => con_out(&format!("初始化显示器失败：{}", e)),
    }
}

/// 演练：只打印判定，不改亮度
fn run_dry() {
    let steam = game::scan_steam_exes();
    let manual = game::load_manual_games();
    let exclude = game::load_exclude_list();
    let games = game::merge_game_lists(&steam, &manual, &exclude);
    let cfg = config::load_config();
    loop {
        let (in_game, proc, why) = game::detect_game(&games, cfg.fullscreen_as_game, &exclude);
        con_out(&format!(
            "{} {} | {} | {}",
            now_hms(),
            if in_game { "游戏" } else { "平时" },
            proc.as_deref().unwrap_or("None"),
            why
        ));
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}