//! 配置读写与开机自启动
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::logger;
use crate::win::{self, HKEY_CURRENT_USER};

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_NAME: &str = "AutoBrightness";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct WindowPos {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub bright_game: i32,
    pub bright_idle: i32,
    pub fade_seconds: f64,
    pub poll_interval: f64,
    pub fullscreen_as_game: bool,
    pub auto_enabled: bool,
    /// 上次关闭时的窗口位置（物理像素），下次启动尽量回到那里
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_pos: Option<WindowPos>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            bright_game: 50,
            bright_idle: 5,
            fade_seconds: 1.0,
            poll_interval: 2.0,
            fullscreen_as_game: false,
            auto_enabled: true,
            window_pos: None,
        }
    }
}

/// 与 Python 内置 round() 一致的银行家舍入（四舍六入五成双）
pub fn py_round(x: f64) -> f64 {
    let f = x.floor();
    let diff = x - f;
    if diff > 0.5 {
        f + 1.0
    } else if diff < 0.5 || (f as i64) % 2 == 0 {
        f
    } else {
        f + 1.0
    }
}

pub fn config_path() -> PathBuf {
    logger::data_dir().join("config.json")
}

fn num(obj: &serde_json::Map<String, Value>, key: &str, lo: f64, hi: f64, step: Option<f64>, default: f64) -> f64 {
    let v = match obj.get(key) {
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    };
    match v {
        Some(x) if x.is_finite() => {
            let mut n = x.clamp(lo, hi);
            if let Some(s) = step {
                n = py_round(n / s) * s;
            }
            n.clamp(lo, hi)
        }
        _ => default,
    }
}

/// 解析配置 JSON（兼容 UTF-8 BOM）：类型不对用默认值，数值越界自动夹紧。
/// 旧版本配置里的 `monitor` 等多屏字段会被忽略，保存时不再写出。
pub fn parse_config_str(text: &str) -> Config {
    let mut cfg = Config::default();
    let cleaned = text.trim_start_matches('\u{feff}');
    let data: Value = match serde_json::from_str::<Value>(cleaned).ok() {
        Some(v) => v,
        None => return cfg,
    };
    let Some(obj) = data.as_object() else {
        return cfg;
    };

    cfg.bright_game = num(obj, "bright_game", 0.0, 100.0, Some(1.0), cfg.bright_game as f64) as i32;
    cfg.bright_idle = num(obj, "bright_idle", 0.0, 100.0, Some(1.0), cfg.bright_idle as f64) as i32;
    cfg.fade_seconds = num(obj, "fade_seconds", 0.0, 5.0, Some(0.1), cfg.fade_seconds);
    cfg.poll_interval = num(obj, "poll_interval", 0.5, 60.0, None, cfg.poll_interval);

    if let Some(b) = obj.get("fullscreen_as_game").and_then(|v| v.as_bool()) {
        cfg.fullscreen_as_game = b;
    }
    if let Some(b) = obj.get("auto_enabled").and_then(|v| v.as_bool()) {
        cfg.auto_enabled = b;
    }
    if let Some(Value::Object(o)) = obj.get("window_pos") {
        let x = o.get("x").and_then(|v| v.as_i64());
        let y = o.get("y").and_then(|v| v.as_i64());
        if let (Some(x), Some(y)) = (x, y) {
            if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) {
                cfg.window_pos = Some(WindowPos { x, y });
            }
        }
    }
    cfg
}

/// 读取并严格校验配置：类型不对用默认值，数值越界自动夹紧。
pub fn load_config() -> Config {
    match std::fs::read_to_string(logger::resolve_read_path("config.json")) {
        Ok(s) => parse_config_str(&s),
        Err(_) => Config::default(),
    }
}

/// 保存配置：先写 .tmp 再原子替换
pub fn save_config(cfg: &Config) {
    let path = config_path();
    let mut tmp_name = path.clone().into_os_string();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);
    let result = (|| -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(cfg).map_err(io::Error::other)?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    })();
    if let Err(e) = result {
        logger::warn(format!("保存配置失败: {}", e));
    }
}

// ------------------------- 开机自启动（任务计划程序 + 旧 Run 键兼容） -------------------------
pub const TASK_NAME: &str = "AutoBrightness";

fn hidden_schtasks(args: &[&str]) -> Result<bool, io::Error> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("schtasks.exe")
        .args(args)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output()?;
    if out.status.success() {
        return Ok(true);
    }
    let msg = format!(
        "{}{}",
        win::decode_oem(&out.stdout),
        win::decode_oem(&out.stderr)
    )
    .trim()
    .to_string();
    Err(io::Error::other(if msg.is_empty() {
        format!("schtasks 退出码 {}", out.status.code().unwrap_or(-1))
    } else {
        msg
    }))
}

/// 「登录时触发」计划任务是否存在（只读查询，普通权限即可）
pub fn task_exists() -> bool {
    use std::os::windows::process::CommandExt;
    match std::process::Command::new("schtasks.exe")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(0x08000000)
        .output()
    {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

/// 创建/覆盖计划任务：登录当前用户时以普通权限运行 `AutoBrightness.exe --minimized`（需管理员权限执行）
pub fn task_install() -> Result<(), io::Error> {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tr = if exe.contains(' ') {
        format!("\"{}\" --minimized", exe)
    } else {
        format!("{} --minimized", exe)
    };
    hidden_schtasks(&["/Create", "/TN", TASK_NAME, "/TR", &tr, "/SC", "ONLOGON", "/RL", "LIMITED", "/F"]).map(|_| ())
}

/// 删除计划任务（需管理员权限；不存在视为成功）
pub fn task_remove() -> Result<(), io::Error> {
    if !task_exists() {
        return Ok(());
    }
    hidden_schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]).map(|_| ())
}

/// 用 UAC 提权运行自身助手：Ok(true)=已提权启动，Ok(false)=用户取消 UAC，Err=其它失败
fn run_elevated(params: &str) -> Result<bool, io::Error> {
    let exe = std::env::current_exe().map_err(io::Error::other)?;
    let verb = win::wide("runas");
    let file = win::wide_os(exe.as_os_str());
    let par = win::wide(params);
    let ret = unsafe {
        win::ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            par.as_ptr(),
            std::ptr::null(),
            0, // SW_HIDE
        )
    };
    if ret > 32 {
        Ok(true)
    } else if ret == 5 {
        Ok(false) // SE_ERR_ACCESSDENIED：用户在 UAC 里点了“否”
    } else {
        Err(io::Error::other(format!("ShellExecuteW 返回 {}", ret)))
    }
}

fn wait_task_state(want: bool, timeout_ms: u64) -> bool {
    let steps = timeout_ms / 100;
    for _ in 0..steps {
        if task_exists() == want {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    task_exists() == want
}

/// 是否已设置开机自启（计划任务 或 旧的 HKCU Run 键）
pub fn is_autostart() -> bool {
    task_exists() || run_value_exists()
}

/// 旧的 HKCU\...\Run 值是否存在
fn run_value_exists() -> bool {
    unsafe {
        let mut hk: win::HKEY = 0;
        let sub = win::wide(RUN_KEY);
        if win::RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, win::KEY_QUERY_VALUE, &mut hk) != 0 {
            return false;
        }
        let name = win::wide(RUN_NAME);
        let mut typ: u32 = 0;
        let mut buf = [0u16; 1024];
        let mut cb: u32 = (buf.len() * 2) as u32;
        let rc = win::RegQueryValueExW(
            hk,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut typ,
            buf.as_mut_ptr() as *mut u8,
            &mut cb,
        );
        win::RegCloseKey(hk);
        if rc != 0 {
            return false;
        }
        let chars = (cb as usize / 2).min(buf.len());
        !win::from_wide(&buf[..chars]).is_empty()
    }
}

/// 删除旧的 HKCU Run 键值（不存在不算错）
fn remove_run_value() -> Result<(), io::Error> {
    unsafe {
        let mut hk: win::HKEY = 0;
        let sub = win::wide(RUN_KEY);
        let rc = win::RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, win::KEY_SET_VALUE, &mut hk);
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc));
        }
        let name = win::wide(RUN_NAME);
        let rc = win::RegDeleteValueW(hk, name.as_ptr());
        win::RegCloseKey(hk);
        if rc == 0 || rc == 2 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(rc))
        }
    }
}

/// 开机自启动开关：优先登记「登录触发」计划任务（需要一次 UAC 管理员确认），登记成功后清掉旧 Run 键。
/// 若当前进程已有管理员权限则直接登记；否则通过提权助手 `--task-install` / `--task-remove` 完成。
pub fn set_autostart(enable: bool) -> Result<(), String> {
    if enable {
        if task_install().is_ok() {
            let _ = remove_run_value();
            return Ok(());
        }
        match run_elevated("--task-install") {
            Ok(true) => {
                if wait_task_state(true, 8000) {
                    let _ = remove_run_value();
                    Ok(())
                } else {
                    Err("计划任务没有创建成功，详见日志".to_string())
                }
            }
            Ok(false) => Err("已取消管理员确认，开机自启动未更改".to_string()),
            Err(e) => Err(format!("无法请求管理员权限：{}", e)),
        }
    } else {
        if task_exists() {
            match run_elevated("--task-remove") {
                Ok(true) => {
                    if !wait_task_state(false, 8000) {
                        return Err("计划任务未能删除，详见日志".to_string());
                    }
                }
                Ok(false) => return Err("已取消管理员确认，开机自启动未更改".to_string()),
                Err(e) => return Err(format!("无法请求管理员权限：{}", e)),
            }
        }
        remove_run_value().map_err(|e| format!("删除开机自启动项失败：{}", e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_valid() {
        let c = Config::default();
        assert_eq!(c.bright_game, 50);
        assert_eq!(c.bright_idle, 5);
        assert_eq!(c.fade_seconds, 1.0);
        assert_eq!(c.poll_interval, 2.0);
        assert!(!c.fullscreen_as_game);
        assert!(c.auto_enabled);
    }

    #[test]
    fn py_round_matches_python() {
        assert_eq!(py_round(0.5), 0.0);
        assert_eq!(py_round(1.5), 2.0);
        assert_eq!(py_round(2.5), 2.0);
        assert_eq!(py_round(3.5), 4.0);
        assert_eq!(py_round(-2.5), -2.0);
        assert_eq!(py_round(55.5), 56.0);
        assert_eq!(py_round(56.5), 56.0);
    }

    #[test]
    fn number_clamp_and_types() {
        let mut m = serde_json::Map::new();
        m.insert("bright_game".into(), serde_json::json!(150));
        m.insert("bright_idle".into(), serde_json::json!(-3));
        m.insert("fade_seconds".into(), serde_json::json!(9.9));
        m.insert("poll_interval".into(), serde_json::json!(0.1));
        assert_eq!(num(&m, "bright_game", 0.0, 100.0, Some(1.0), 0.0), 100.0);
        assert_eq!(num(&m, "bright_idle", 0.0, 100.0, Some(1.0), 0.0), 0.0);
        assert_eq!(num(&m, "fade_seconds", 0.0, 5.0, Some(0.1), 0.0), 5.0);
        assert_eq!(num(&m, "poll_interval", 0.5, 60.0, None, 0.0), 0.5);
        // 非数字 / bool 用默认
        m.insert("fade_seconds".into(), serde_json::json!("fast"));
        assert_eq!(num(&m, "fade_seconds", 0.0, 5.0, Some(0.1), 1.0), 1.0);
        m.insert("bright_game".into(), serde_json::json!(true));
        assert_eq!(num(&m, "bright_game", 0.0, 100.0, Some(1.0), 50.0), 50.0);
    }

    #[test]
    fn stress_parse_config_bom_and_malformed() {
        let with_bom = "\u{feff}{\"bright_game\":42,\"bright_idle\":1,\"fullscreen_as_game\":false,\"fade_seconds\":2.5}";
        let c = parse_config_str(with_bom);
        assert_eq!(c.bright_game, 42);
        assert_eq!(c.bright_idle, 1);
        assert!(!c.fullscreen_as_game);
        assert!((c.fade_seconds - 2.5).abs() < 1e-9);

        let samples = [
            "",
            "\u{feff}",
            "{broken json",
            "[]",
            "null",
            "{\"bright_game\":-999,\"bright_idle\":999,\"fade_seconds\":-5,\"poll_interval\":9999}",
            "{\"bright_game\":null,\"bright_idle\":\"abc\",\"fullscreen_as_game\":123}",
        ];
        for _ in 0..200 {
            for s in samples {
                let parsed = parse_config_str(s);
                assert!((0..=100).contains(&parsed.bright_game));
                assert!((0..=100).contains(&parsed.bright_idle));
                assert!((0.0..=5.0).contains(&parsed.fade_seconds));
                assert!((0.5..=60.0).contains(&parsed.poll_interval));
            }
        }
    }
}