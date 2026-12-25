//! 滚动日志：auto_brightness.log（512 KB × 2 备份），行格式 `MM-DD HH:MM:SS 消息`
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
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
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 程序所在目录（只读资源如 icon.ico 与默认模板目录）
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

fn is_dir_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".autobrightness_probe_{}", std::process::id()));
    match OpenOptions::new().write(true).create(true).truncate(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn resolve_data_dir(base: &Path, fallback: Option<PathBuf>) -> PathBuf {
    if is_dir_writable(base) {
        return base.to_path_buf();
    }
    if let Some(fb) = fallback {
        let _ = fs::create_dir_all(&fb);
        return fb;
    }
    base.to_path_buf()
}

/// 统一可写数据目录：优先检测 `base_dir()` 可写，不可写则回退 `%LOCALAPPDATA%\AutoBrightness` 并确保目录存在
pub fn data_dir() -> PathBuf {
    DATA_DIR
        .get_or_init(|| resolve_data_dir(&base_dir(), local_appdata_dir()))
        .clone()
}

/// 读取数据文件时的路径解析：优先 `data_dir()/name`，若不存在则向后兼容回退 `base_dir()/name`
pub fn resolve_read_path(name: &str) -> PathBuf {
    resolve_read_path_in(&data_dir(), &base_dir(), name)
}

fn resolve_read_path_in(data: &Path, base: &Path, name: &str) -> PathBuf {
    let primary = data.join(name);
    if primary.exists() {
        return primary;
    }
    if data != base {
        let fallback = base.join(name);
        if fallback.exists() {
            return fallback;
        }
    }
    primary
}

/// 初始化日志文件：使用统一可写数据目录，必要时再回退 `%LOCALAPPDATA%\AutoBrightness`
pub fn init() {
    if LOGGER.get().is_some() {
        return;
    }
    let mut candidates: Vec<PathBuf> = vec![data_dir()];
    if let Some(d) = local_appdata_dir() {
        if !candidates.contains(&d) {
            candidates.push(d);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_path_prefers_data_dir_and_falls_back_to_base_dir() {
        let root = std::env::temp_dir().join(format!("ab_logger_test_{}", std::process::id()));
        let data = root.join("data");
        let base = root.join("base");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&base).unwrap();

        // 仅 base 存在时回退读取 base
        fs::write(base.join("games.txt"), "hades\n").unwrap();
        assert_eq!(resolve_read_path_in(&data, &base, "games.txt"), base.join("games.txt"));

        // data 与 base 同时存在时优先 data
        fs::write(data.join("games.txt"), "celeste\n").unwrap();
        assert_eq!(resolve_read_path_in(&data, &base, "games.txt"), data.join("games.txt"));

        // 都不存在时返回 data 路径
        assert_eq!(resolve_read_path_in(&data, &base, "exclude.txt"), data.join("exclude.txt"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_data_dir_falls_back_when_base_unwritable() {
        let root = std::env::temp_dir().join(format!("ab_datadir_test_{}", std::process::id()));
        let fb = root.join("fallback");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        // 用已存在的普通文件冒充目录，使其无法 create_dir_all / 写入
        let fake_base = root.join("not_a_dir");
        fs::write(&fake_base, "readonly").unwrap();

        let chosen = resolve_data_dir(&fake_base, Some(fb.clone()));
        assert_eq!(chosen, fb);
        assert!(fb.is_dir());

        let _ = fs::remove_dir_all(&root);
    }
}