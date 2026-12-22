//! 滚动日志：auto_brightness.log（512 KB × 2 备份），行格式 `MM-DD HH:MM:SS 消息`
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::win;

const LOG_MAX_BYTES: u64 = 512 * 1024;
const LOG_BACKUPS: usize = 2;
const LOG_NAME: &str = "auto_brightness.log";

struct LogState {
    file: Option<File>,
    path: PathBuf,
    size: u64,
}

static LOGGER: OnceLock<Mutex<LogState>> = OnceLock::new();
static BASE: OnceLock<PathBuf> = OnceLock::new();

/// 程序所在目录（配置 / 日志 / games.txt 都放这里）
pub fn base_dir() -> PathBuf {
    BASE.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    })
    .clone()
}

fn local_appdata_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("AutoBrightness"))
}

/// 初始化日志文件：先试 exe 同目录，不可写则退到 %LOCALAPPDATA%\AutoBrightness
pub fn init() {
    if LOGGER.get().is_some() {
        return;
    }
    let mut candidates: Vec<PathBuf> = vec![base_dir()];
    if let Some(d) = local_appdata_dir() {
        candidates.push(d);
    }
    for dir in candidates {
        if fs::create_dir_all(&dir).is_err() {
            continue;
        }
        let path = dir.join(LOG_NAME);
        match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(f) => {
                let size = f.metadata().map(|m| m.len()).unwrap_or(0);
                let state = LogState {
                    file: Some(f),
                    path,
                    size,
                };
                let _ = LOGGER.set(Mutex::new(state));
                return;
            }
            Err(_) => continue,
        }
    }
}

fn now_stamp() -> String {
    let mut st = win::SYSTEMTIME::default();
    unsafe {
        win::GetLocalTime(&mut st);
    }
    format!(
        "{:02}-{:02} {:02}:{:02}:{:02}",
        st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

fn rotate(state: &mut LogState) {
    state.file = None;
    let path = state.path.clone();
    // path.log.2 → 删除；.log.1 → .log.2；.log → .log.1
    let backup = |n: usize| -> PathBuf {
        let mut name = path.clone().into_os_string();
        name.push(format!(".{}", n));
        PathBuf::from(name)
    };
    if LOG_BACKUPS >= 2 {
        let _ = fs::remove_file(backup(2));
        let _ = fs::rename(backup(1), backup(2));
    }
    let _ = fs::rename(&path, backup(1));
    if let Ok(f) = OpenOptions::new().create(true).append(true).open(&path) {
        state.size = f.metadata().map(|m| m.len()).unwrap_or(0);
        state.file = Some(f);
    } else {
        state.size = 0;
    }
}

fn write_line(msg: &str) {
    let Some(l) = LOGGER.get() else {
        return;
    };
    let Ok(mut g) = l.lock() else {
        return;
    };
    if g.file.is_none() {
        return;
    }
    let line = format!("{} {}\n", now_stamp(), msg);
    let bytes = line.as_bytes();
    if let Some(f) = g.file.as_mut() {
        if f.write_all(bytes).is_err() {
            return;
        }
        let _ = f.flush();
    }
    g.size += bytes.len() as u64;
    if g.size > LOG_MAX_BYTES {
        rotate(&mut g);
    }
}

pub fn info(msg: impl AsRef<str>) {
    write_line(msg.as_ref());
}

pub fn warn(msg: impl AsRef<str>) {
    write_line(msg.as_ref());
}