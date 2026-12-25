//! 游戏判定：前台进程、全屏判断、Steam 扫描、手动名单
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

use crate::logger;
use crate::win::*;

/// 全屏也不算游戏的进程（浏览器 / 播放器 / 系统界面等）
pub const EXCLUDE_FULLSCREEN: &[&str] = &[
    "explorer.exe", "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe",
    "vivaldi.exe", "360chrome.exe", "qqbrowser.exe", "quark.exe",
    "mpv.exe", "vlc.exe", "potplayer.exe", "potplayer64.exe", "potplayermini.exe",
    "potplayermini64.exe", "wmplayer.exe", "mpc-hc64.exe", "mpc-hc.exe", "mpc-be64.exe",
    "bilibili.exe", "qqmusic.exe", "cloudmusic.exe", "kugou.exe",
    "code.exe", "devenv.exe", "pycharm64.exe", "idea64.exe", "windowsterminal.exe",
    "applicationframehost.exe", "searchhost.exe", "startmenuexperiencehost.exe",
    "systemsettings.exe", "taskmgr.exe", "notepad.exe",
    // 桌面整理 / 桌面壁纸类常驻程序（窗口铺满桌面，会被误判成全屏游戏）
    "desktopmgr.exe", "desktopmgr64.exe", "deskwallpaper.exe", "lauchwallpaper.exe",
    // 截图 / 启动器 / 聊天软件：截图选区时会创建全屏覆盖层窗口，不是游戏
    "utools.exe", "snipaste.exe", "pixpin.exe", "snippingtool.exe", "screenclippinghost.exe",
    "screensketch.exe", "sgtool.exe", "weixin.exe", "wechat.exe", "qq.exe", "tim.exe",
    "dingtalk.exe", "feishu.exe", "lark.exe",
];

/// 安装器 / 运行时 / 壁纸引擎组件之类的非游戏 exe 关键字（忽略大小写）
const JUNK_TOKENS: &[&str] = &[
    "unins", "vcredist", "dxsetup", "dxwebsetup", "directx", "redist", "setup", "install",
    "crashhandler", "crashreport", "unitycrashhandler", "oalinst", "dotnet", "createprocess",
    "cleanup",
    // Wallpaper Engine 及其辅助工具（在 Steam 库里但不是游戏）
    "wallpaper", "apputil", "diagnostics", "resourcecompiler", "steamredownloadfixer",
    "unittestscene", "winrtutil", "crash_reporter", "crs-handler",
];

pub fn is_junk_exe(lower_name: &str) -> bool {
    JUNK_TOKENS.iter().any(|t| lower_name.contains(t))
}

pub fn is_excluded_fullscreen(lower_name: &str) -> bool {
    EXCLUDE_FULLSCREEN.contains(&lower_name)
}

/// 全屏兜底是否排除该进程：内置排除表 + exclude.txt 自定义名单
pub fn is_fullscreen_excluded(lower_name: &str, extra: &HashSet<String>) -> bool {
    is_excluded_fullscreen(lower_name) || extra.contains(lower_name)
}

/// 按 PID 取进程名（小写 exe 文件名）；拿不到返回 None
fn process_name_of_pid(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if h == 0 {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut size: u32 = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(h);
        if ok != 0 {
            let path = String::from_utf16_lossy(&buf[..size as usize]);
            let name = path
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or("")
                .to_lowercase();
            Some(name)
        } else {
            None
        }
    }
}

/// 返回 (进程名小写, hwnd)；拿不到进程名时进程名为 None
pub fn foreground_process() -> (Option<String>, HWND) {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return (None, 0);
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return (None, hwnd);
        }
        (process_name_of_pid(pid), hwnd)
    }
}

/// 判定窗口矩形是否覆盖目标显示器矩形（支持主屏及多屏负坐标/偏移坐标）
pub fn rect_covers_monitor(win_rect: RECT, mon_rect: RECT) -> bool {
    if mon_rect.right <= mon_rect.left || mon_rect.bottom <= mon_rect.top {
        return false;
    }
    win_rect.left <= mon_rect.left
        && win_rect.top <= mon_rect.top
        && win_rect.right >= mon_rect.right
        && win_rect.bottom >= mon_rect.bottom
}

pub fn is_fullscreen(hwnd: HWND) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if hmon != 0 {
            let mut mi: MONITORINFOEXW = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(hmon, &mut mi) != 0 {
                return rect_covers_monitor(rect, mi.rcMonitor);
            }
        }
        // 获取所在显示器信息失败时回退原主屏度量
        let mon_rect = RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        };
        rect_covers_monitor(rect, mon_rect)
    }
}

struct FsSearch<'a> {
    pid: u32,
    name: &'a str,
    found: bool,
}

unsafe extern "system" fn fullscreen_window_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
    let s = &mut *(lparam as *mut FsSearch);
    if s.found {
        return 0;
    }
    if IsWindowVisible(hwnd) == 0 || !is_fullscreen(hwnd) {
        return 1;
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == s.pid || process_name_of_pid(pid).as_deref() == Some(s.name) {
        s.found = true;
        return 0;
    }
    1
}

/// 判断该进程（同 PID 或同 exe 名的多进程）是否拥有可见的全屏顶层窗口。
/// 全屏程序弹出不满屏的浮层/控制条抢走前台时，主全屏窗口仍属于它，借此不会误判成退出游戏。
pub fn has_fullscreen_window(pid: u32, lower_name: &str) -> bool {
    let mut s = FsSearch {
        pid,
        name: lower_name,
        found: false,
    };
    unsafe {
        EnumWindows(Some(fullscreen_window_cb), &mut s as *mut FsSearch as LPARAM);
    }
    s.found
}

fn reg_string(root: HKEY, subkey: &str, name: &str) -> Option<String> {
    unsafe {
        let mut hk: HKEY = 0;
        let sub = wide(subkey);
        if RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_QUERY_VALUE, &mut hk) != 0 {
            return None;
        }
        let nm = wide(name);
        let mut typ: u32 = 0;
        let mut buf = [0u16; 2048];
        let mut cb: u32 = (buf.len() * 2) as u32;
        let rc = RegQueryValueExW(
            hk,
            nm.as_ptr(),
            std::ptr::null_mut(),
            &mut typ,
            buf.as_mut_ptr() as *mut u8,
            &mut cb,
        );
        RegCloseKey(hk);
        if rc != 0 {
            return None;
        }
        let chars = (cb as usize / 2).min(buf.len());
        Some(from_wide(&buf[..chars]))
    }
}

/// 从 libraryfolders.vdf 中提取所有 "path" 字段（把 \\ 还原为 \）
pub fn parse_library_paths(vdf: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = vdf.as_bytes();
    let needle = b"\"path\"";
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let mut j = i + needle.len();
            while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' {
                j += 1;
                let start = j;
                while j < bytes.len() && bytes[j] != b'"' {
                    j += 1;
                }
                if j <= bytes.len() && j > start {
                    let raw = &vdf[start..j];
                    out.push(raw.replace("\\\\", "\\"));
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn collect_exes(dir: &Path, depth: u32, out: &mut HashSet<String>) {
    // Wallpaper Engine 整个目录都是壁纸工具，不算游戏
    if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
        if name.eq_ignore_ascii_case("wallpaper_engine") {
            return;
        }
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let lower = name.to_lowercase();
                if lower.ends_with(".exe") && !is_junk_exe(&lower) {
                    out.insert(lower);
                }
            }
        } else if ft.is_dir() && depth < 3 {
            collect_exes(&path, depth + 1, out);
        }
    }
}

/// 扫描所有 Steam 库中 steamapps/common 下的 .exe 文件名
pub fn scan_steam_exes() -> HashSet<String> {
    let mut libs: BTreeSet<String> = BTreeSet::new();
    if let Some(p) = reg_string(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath") {
        libs.insert(p);
    }
    let initial: Vec<String> = libs.iter().cloned().collect();
    for p in initial {
        let vdf = Path::new(&p).join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(&vdf) {
            for path in parse_library_paths(&text) {
                libs.insert(path);
            }
        }
    }
    let mut exes: HashSet<String> = HashSet::new();
    for lib in &libs {
        let common = Path::new(lib).join("steamapps").join("common");
        if common.is_dir() {
            collect_exes(&common, 0, &mut exes);
        }
    }
    exes
}

/// 名单类文本解析（games.txt / exclude.txt 共用）：一行一个 exe 文件名，可不带 .exe，# 开头为注释
pub fn parse_name_list(text: &str) -> HashSet<String> {
    let mut result = HashSet::new();
    let text = text.trim_start_matches('\u{feff}');
    for line in text.lines() {
        let line = line.trim().to_lowercase();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.ends_with(".exe") {
            result.insert(line);
        } else {
            result.insert(format!("{}.exe", line));
        }
    }
    result
}

/// 手动游戏名单 games.txt：一行一个 exe 文件名（不带 .exe 也行）
pub fn load_manual_games() -> HashSet<String> {
    let path = logger::resolve_read_path("games.txt");
    match fs::read_to_string(&path) {
        Ok(text) => parse_name_list(&text),
        Err(_) => HashSet::new(),
    }
}

/// 自定义全屏排除名单 exclude.txt（不改代码就能把误判的软件拉黑）
pub fn exclude_file_path() -> std::path::PathBuf {
    logger::data_dir().join("exclude.txt")
}

pub const EXCLUDE_TEMPLATE: &str = "# 全屏也不算游戏的程序：一行一个 exe 文件名（不区分大小写，可不带 .exe）\n# 例：\n# gameoverlayui\n# notepad\n";

pub fn load_exclude_list() -> HashSet<String> {
    match fs::read_to_string(logger::resolve_read_path("exclude.txt")) {
        Ok(text) => parse_name_list(&text),
        Err(_) => HashSet::new(),
    }
}

/// 确保 exclude.txt 存在（不存在时优先复制只读目录模板，否则写默认模板，方便用户直接编辑）
pub fn ensure_exclude_file() {
    let path = exclude_file_path();
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let base_file = logger::base_dir().join("exclude.txt");
        if base_file != path && base_file.exists() {
            if let Ok(content) = fs::read_to_string(&base_file) {
                let _ = fs::write(&path, content);
                return;
            }
        }
        let _ = fs::write(&path, EXCLUDE_TEMPLATE);
    }
}

/// 返回 (是否游戏, 进程名, 原因)
pub fn detect_game(
    game_set: &HashSet<String>,
    fullscreen_as_game: bool,
    extra_exclude: &HashSet<String>,
) -> (bool, Option<String>, &'static str) {
    let (proc, hwnd) = foreground_process();
    if hwnd == 0 {
        return (false, None, "无前台窗口");
    }
    if let Some(p) = &proc {
        if game_set.contains(p) {
            return (true, proc, "游戏名单");
        }
    }
    // 拿不到进程名（管理员进程等）时，仍保留 hwnd 做全屏兜底
    let excluded = match &proc {
        Some(p) => is_fullscreen_excluded(p, extra_exclude),
        None => false,
    };
    if fullscreen_as_game && !excluded {
        if is_fullscreen(hwnd) {
            return (true, proc, "全屏窗口");
        }
        // 前台窗口本身不满屏时（如全屏程序弹出的控制条、选集浮层），
        // 只要它所属进程仍有可见的全屏窗口，就仍按全屏窗口处理
        if let Some(p) = &proc {
            let mut pid: u32 = 0;
            unsafe {
                GetWindowThreadProcessId(hwnd, &mut pid);
            }
            if pid != 0 && has_fullscreen_window(pid, p) {
                return (true, proc, "全屏窗口");
            }
        }
    }
    (false, proc, "非游戏")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn junk_filter() {
        assert!(is_junk_exe("vcredist_x64.exe"));
        assert!(is_junk_exe("UnityCrashHandler64.exe".to_lowercase().as_str()));
        assert!(is_junk_exe("setup.exe"));
        assert!(is_junk_exe("wallpaperui.exe"));
        assert!(is_junk_exe("wallpaper64.exe"));
        assert!(is_junk_exe("apputil32.exe"));
        assert!(is_junk_exe("crs-handler.exe"));
        assert!(!is_junk_exe("hades.exe"));
        assert!(!is_junk_exe("helldivers2.exe"));
    }

    #[test]
    fn exclude_list() {
        assert!(is_excluded_fullscreen("chrome.exe"));
        assert!(is_excluded_fullscreen("desktopmgr64.exe"));
        assert!(is_excluded_fullscreen("utools.exe"));
        assert!(is_excluded_fullscreen("snipaste.exe"));
        assert!(is_excluded_fullscreen("snippingtool.exe"));
        assert!(is_excluded_fullscreen("weixin.exe"));
        assert!(!is_excluded_fullscreen("hades.exe"));
    }

    #[test]
    fn name_list_parse() {
        let set = parse_name_list("\u{feff}# 注释\nUtools\nsnipaste.exe\n\n  # x\nNotepad.EXE\n");
        assert!(set.contains("utools.exe"));
        assert!(set.contains("snipaste.exe"));
        assert!(set.contains("notepad.exe"));
        assert_eq!(set.len(), 3);
    }

    #[test]
    fn custom_exclude_works() {
        let extra = parse_name_list("notepad\nmycapture.exe\n");
        assert!(is_fullscreen_excluded("mycapture.exe", &extra));
        assert!(is_fullscreen_excluded("notepad.exe", &extra));
        assert!(is_fullscreen_excluded("utools.exe", &extra)); // 内置排除表仍然生效
        assert!(!is_fullscreen_excluded("hades.exe", &extra));
        assert!(!is_fullscreen_excluded("mycapture.exe", &HashSet::new()));
    }

    #[test]
    fn vdf_parse() {
        let vdf = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}"#;
        let paths = parse_library_paths(vdf);
        assert_eq!(paths, vec![r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]);
    }

    #[test]
    fn rect_covers_monitor_multi_display() {
        // 主屏 (0, 0, 1920, 1080)
        let primary = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert!(rect_covers_monitor(
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            primary
        ));
        assert!(rect_covers_monitor(
            RECT { left: -8, top: -8, right: 1928, bottom: 1088 },
            primary
        ));
        // 主屏非全屏窗口
        assert!(!rect_covers_monitor(
            RECT { left: 100, top: 100, right: 1820, bottom: 980 },
            primary
        ));
        assert!(!rect_covers_monitor(
            RECT { left: 0, top: 0, right: 1920, bottom: 1040 },
            primary
        ));

        // 左侧副屏（负坐标）
        let left_mon = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        assert!(rect_covers_monitor(
            RECT { left: -1920, top: 0, right: 0, bottom: 1080 },
            left_mon
        ));
        assert!(!rect_covers_monitor(
            RECT { left: -1900, top: 0, right: 0, bottom: 1080 },
            left_mon
        ));

        // 右侧偏移副屏（正偏移 + 纵向负偏移）
        let right_mon = RECT { left: 2560, top: -200, right: 4480, bottom: 880 };
        assert!(rect_covers_monitor(
            RECT { left: 2560, top: -200, right: 4480, bottom: 880 },
            right_mon
        ));
        assert!(!rect_covers_monitor(
            RECT { left: 2560, top: -100, right: 4480, bottom: 880 },
            right_mon
        ));

        // 无效显示器矩形
        assert!(!rect_covers_monitor(
            primary,
            RECT { left: 0, top: 0, right: 0, bottom: 0 }
        ));
    }
}