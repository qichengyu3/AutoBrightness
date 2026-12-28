//! 原生 Win32 FFI 声明（不依赖任何第三方绑定 crate）
#![allow(non_snake_case, non_upper_case_globals, dead_code, clippy::upper_case_acronyms)]

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;

pub type HWND = isize;
pub type HINSTANCE = isize;
pub type HICON = isize;
pub type HCURSOR = isize;
pub type HDC = isize;
pub type HBITMAP = isize;
pub type HMENU = isize;
pub type HANDLE = isize;
pub type HKEY = isize;
pub type HMONITOR = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;

// ------------------------- 常用常量 -------------------------
pub const HKEY_CURRENT_USER: HKEY = 0x80000001u32 as i32 as isize;
pub const KEY_QUERY_VALUE: u32 = 0x0001;
pub const KEY_SET_VALUE: u32 = 0x0002;
pub const REG_SZ: u32 = 1;

pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;
pub const SM_CXICON: i32 = 11;
pub const SM_CXSMICON: i32 = 49;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub const MONITORINFOF_PRIMARY: u32 = 1;

pub const WM_NULL: u32 = 0x0000;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUERYENDSESSION: u32 = 0x0011;
pub const WM_ENDSESSION: u32 = 0x0016;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_NCCREATE: u32 = 0x0081;
pub const WM_NCLBUTTONUP: u32 = 0x00A2;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const MK_LBUTTON: usize = 0x0001;
pub const WM_CONTEXTMENU: u32 = 0x007B;
pub const WM_DISPLAYCHANGE: u32 = 0x007E;
pub const WM_POWERBROADCAST: u32 = 0x0218;
pub const PBT_APMRESUMESUSPEND: usize = 0x0007;
pub const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
pub const WM_APP_TRAY: u32 = 0x8000 + 1;
pub const WM_APP_SHOW: u32 = 0x8000 + 2;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_HOTKEY: u32 = 0x0312;
pub const WM_EXITSIZEMOVE: u32 = 0x0232;

pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const VK_UP: u32 = 0x26;
pub const VK_DOWN: u32 = 0x28;

pub const GWL_STYLE: i32 = -16;
pub const GWLP_USERDATA: i32 = -21;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SW_SHOWMINIMIZED: i32 = 2;
pub const SW_SHOW: i32 = 5;
pub const SW_MINIMIZE: i32 = 6;
pub const SW_RESTORE: i32 = 9;

pub const HWND_TOPMOST: HWND = -1;
pub const HWND_NOTOPMOST: HWND = -2;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;

pub const MB_OK: u32 = 0x0000;
pub const MB_ICONERROR: u32 = 0x0010;
pub const MB_ICONINFORMATION: u32 = 0x0040;

pub const WS_CAPTION: u32 = 0x00C00000;
pub const WS_SYSMENU: u32 = 0x00080000;
pub const WS_MINIMIZEBOX: u32 = 0x00020000;
pub const WS_VISIBLE: u32 = 0x10000000;

pub const CS_VREDRAW: u32 = 0x0001;
pub const CS_HREDRAW: u32 = 0x0002;

pub const SPI_GETWORKAREA: u32 = 0x0030;

pub const MF_STRING: u32 = 0x0000;
pub const MF_POPUP: u32 = 0x0010;
pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_RIGHTBUTTON: u32 = 0x0002;

pub const IMAGE_ICON: u32 = 1;
pub const LR_LOADFROMFILE: u32 = 0x0010;

pub const NIM_ADD: u32 = 0x00000000;
pub const NIM_MODIFY: u32 = 0x00000001;
pub const NIM_DELETE: u32 = 0x00000002;
pub const NIM_SETVERSION: u32 = 0x00000004;
pub const NOTIFYICON_VERSION_4: u32 = 4;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const NIN_SELECT: u32 = 0x0400;
pub const NIN_KEYSELECT: u32 = 0x0401;
pub const NIF_MESSAGE: u32 = 0x00000001;
pub const NIF_ICON: u32 = 0x00000002;
pub const NIF_TIP: u32 = 0x00000004;
pub const NIF_INFO: u32 = 0x00000010;
pub const NIIF_INFO: u32 = 0x00000001;

pub const SRCCOPY: u32 = 0x00CC0020;

pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

pub const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
pub const FILE_TYPE_DISK: u32 = 1;
pub const FILE_TYPE_PIPE: u32 = 3;
pub const INVALID_HANDLE_VALUE: HANDLE = -1;

pub const GENERIC_WRITE: u32 = 0x40000000;
pub const FILE_SHARE_READ: u32 = 1;
pub const FILE_SHARE_WRITE: u32 = 2;
pub const OPEN_EXISTING: u32 = 3;

pub const ERROR_ALREADY_EXISTS: u32 = 183;

// ------------------------- 结构体 -------------------------
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SYSTEMTIME {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDayOfWeek: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
}

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: i32,
    pub rcPaint: RECT,
    pub fRestore: i32,
    pub fIncUpdate: i32,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
pub struct CREATESTRUCTW {
    pub lpCreateParams: *mut c_void,
    pub hInstance: HINSTANCE,
    pub hMenu: HMENU,
    pub hwndParent: HWND,
    pub cy: i32,
    pub cx: i32,
    pub y: i32,
    pub x: i32,
    pub style: i32,
    pub lpszName: *const u16,
    pub lpszClass: *const u16,
    pub dwExStyle: u32,
}

pub type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: Option<WNDPROC>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: isize,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: HICON,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PHYSICAL_MONITOR {
    pub hPhysicalMonitor: HANDLE,
    pub szPhysicalMonitorDescription: [u16; 128],
}

impl Default for PHYSICAL_MONITOR {
    fn default() -> Self {
        PHYSICAL_MONITOR {
            hPhysicalMonitor: 0,
            szPhysicalMonitorDescription: [0u16; 128],
        }
    }
}

#[repr(C)]
pub struct MONITORINFOEXW {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
    pub szDevice: [u16; 32],
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: u32,
    pub hWnd: HWND,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uTimeoutOrVersion: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: [u8; 16],
    pub hBalloonIcon: HICON,
}

pub type MONITORENUMPROC = unsafe extern "system" fn(HMONITOR, HDC, *mut RECT, LPARAM) -> i32;
pub type ENUMWINDOWSPROC = unsafe extern "system" fn(HWND, LPARAM) -> i32;

pub type HWINEVENTHOOK = isize;
pub type WINPROCEX = unsafe extern "system" fn(HWINEVENTHOOK, u32, HWND, i32, i32, u32, u32);

pub const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
pub const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
pub const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;
pub const OBJID_WINDOW: i32 = 0;
pub const CHILDID_SELF: i32 = 0;

// ------------------------- user32 -------------------------
#[link(name = "user32")]
extern "system" {
    pub fn GetForegroundWindow() -> HWND;
    pub fn EnumWindows(cb: Option<ENUMWINDOWSPROC>, lparam: LPARAM) -> i32;
    pub fn IsWindowVisible(hwnd: HWND) -> i32;
    pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    pub fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn EnumDisplayMonitors(
        hdc: HDC,
        rect: *const RECT,
        cb: Option<MONITORENUMPROC>,
        lparam: LPARAM,
    ) -> i32;
    pub fn GetMonitorInfoW(hmon: HMONITOR, info: *mut MONITORINFOEXW) -> i32;
    pub fn MonitorFromWindow(hwnd: HWND, flags: u32) -> HMONITOR;

    pub fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
        exstyle: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HMENU,
        inst: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    pub fn UpdateWindow(hwnd: HWND) -> i32;
    pub fn DestroyWindow(hwnd: HWND) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn SetTimer(hwnd: HWND, id: usize, timeout: u32, func: *mut c_void) -> usize;
    pub fn KillTimer(hwnd: HWND, id: usize) -> i32;
    pub fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: i32) -> i32;
    pub fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32;
    pub fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
    pub fn LoadCursorW(inst: HINSTANCE, name: *const u16) -> HCURSOR;
    pub fn LoadImageW(inst: HINSTANCE, name: *const u16, typ: u32, cx: i32, cy: i32, flags: u32) -> HANDLE;
    pub fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, flags: u32) -> i32;
    pub fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    pub fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    pub fn GetWindowLongW(hwnd: HWND, index: i32) -> i32;
    pub fn IsZoomed(hwnd: HWND) -> i32;
    pub fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    pub fn SetForegroundWindow(hwnd: HWND) -> i32;
    pub fn AllowSetForegroundWindow(pid: u32) -> i32;
    pub fn FindWindowW(class_name: *const u16, window_name: *const u16) -> HWND;
    pub fn RegisterWindowMessageW(msg: *const u16) -> u32;
    pub fn IsIconic(hwnd: HWND) -> i32;
    pub fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, winini: u32) -> i32;
    pub fn AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: i32, exstyle: u32) -> i32;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(menu: HMENU, flags: u32, id: usize, text: *const u16) -> i32;
    pub fn CheckMenuRadioItem(menu: HMENU, first: u32, last: u32, check: u32, flags: u32) -> i32;
    pub fn SetMenuDefaultItem(menu: HMENU, item: u32, bypos: u32) -> i32;
    pub fn TrackPopupMenu(
        menu: HMENU,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: HWND,
        rect: *const RECT,
    ) -> i32;
    pub fn DestroyMenu(menu: HMENU) -> i32;
    pub fn GetCursorPos(pt: *mut POINT) -> i32;
    pub fn PostMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> i32;
    pub fn SetCapture(hwnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> i32;
    pub fn RegisterHotKey(hwnd: HWND, id: i32, fs_modifiers: u32, vk: u32) -> i32;
    pub fn UnregisterHotKey(hwnd: HWND, id: i32) -> i32;
    pub fn SetCursor(cur: HCURSOR) -> HCURSOR;
    pub fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    pub fn GetDpiForSystem() -> u32;
    pub fn GetDpiForWindow(hwnd: HWND) -> u32;
    pub fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        hmod: isize,
        pfn: Option<WINPROCEX>,
        id_process: u32,
        id_thread: u32,
        flags: u32,
    ) -> HWINEVENTHOOK;
    pub fn UnhookWinEvent(hook: HWINEVENTHOOK) -> i32;
}

// ------------------------- kernel32 -------------------------
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> HANDLE;
    pub fn QueryFullProcessImageNameW(h: HANDLE, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
    pub fn CloseHandle(h: HANDLE) -> i32;
    pub fn CreateMutexW(attrs: *mut c_void, initial: i32, name: *const u16) -> HANDLE;
    pub fn SetLastError(code: u32);
    pub fn GetLastError() -> u32;
    pub fn GetLocalTime(st: *mut SYSTEMTIME);
    pub fn GetStdHandle(n: u32) -> HANDLE;
    pub fn GetFileType(h: HANDLE) -> u32;
    pub fn WriteFile(
        h: HANDLE,
        buf: *const u8,
        n: u32,
        written: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    pub fn AttachConsole(pid: u32) -> i32;
    pub fn WriteConsoleW(
        h: HANDLE,
        buf: *const u16,
        n: u32,
        written: *mut u32,
        reserved: *mut c_void,
    ) -> i32;
    pub fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        sa: *mut c_void,
        disposition: u32,
        flags: u32,
        template: HANDLE,
    ) -> HANDLE;
    pub fn GetConsoleMode(h: HANDLE, mode: *mut u32) -> i32;
    pub fn MultiByteToWideChar(
        code_page: u32,
        flags: u32,
        src: *const u8,
        src_len: i32,
        dst: *mut u16,
        dst_len: i32,
    ) -> i32;
}

// ------------------------- gdi32 -------------------------
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, obj: isize) -> isize;
    pub fn DeleteObject(obj: isize) -> i32;
    pub fn DeleteDC(hdc: HDC) -> i32;
    pub fn BitBlt(
        dst: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: HDC,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
}

// ------------------------- shell32 -------------------------
#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(message: u32, data: *const NOTIFYICONDATAW) -> i32;
    pub fn ShellExecuteW(
        hwnd: HWND,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

// ------------------------- advapi32 -------------------------
#[link(name = "advapi32")]
extern "system" {
    pub fn RegOpenKeyExW(hkey: HKEY, subkey: *const u16, options: u32, sam: u32, result: *mut HKEY) -> i32;
    pub fn RegQueryValueExW(
        hkey: HKEY,
        value: *const u16,
        reserved: *mut u32,
        typ: *mut u32,
        data: *mut u8,
        cb: *mut u32,
    ) -> i32;
    pub fn RegSetValueExW(
        hkey: HKEY,
        value: *const u16,
        reserved: u32,
        typ: u32,
        data: *const u8,
        cb: u32,
    ) -> i32;
    pub fn RegDeleteValueW(hkey: HKEY, value: *const u16) -> i32;
    pub fn RegCloseKey(hkey: HKEY) -> i32;
}

// ------------------------- dxva2 (DDC/CI) -------------------------
#[link(name = "dxva2")]
extern "system" {
    pub fn GetNumberOfPhysicalMonitorsFromHMONITOR(hmon: HMONITOR, count: *mut u32) -> i32;
    pub fn GetPhysicalMonitorsFromHMONITOR(
        hmon: HMONITOR,
        count: u32,
        arr: *mut PHYSICAL_MONITOR,
    ) -> i32;
    pub fn GetMonitorBrightness(
        h: HANDLE,
        min: *mut u32,
        cur: *mut u32,
        max: *mut u32,
    ) -> i32;
    pub fn SetMonitorBrightness(h: HANDLE, value: u32) -> i32;
    pub fn DestroyPhysicalMonitors(count: u32, arr: *mut PHYSICAL_MONITOR) -> i32;
}

// ------------------------- 工具函数 -------------------------

/// UTF-8 → UTF-16（带结尾 NUL）
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// OsStr → UTF-16（带结尾 NUL）
pub fn wide_os(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// 定长 WCHAR 数组 → String（截断到第一个 NUL）
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// 把一个字符串写进定长 WCHAR 数组（带 NUL 截断）
pub fn copy_wide(dst: &mut [u16], s: &str) {
    if dst.is_empty() {
        return;
    }
    let w: Vec<u16> = s.encode_utf16().collect();
    let n = w.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&w[..n]);
    dst[n] = 0;
}

/// 把系统 OEM 代码页（中文系统为 GBK）编码的输出字节转成字符串（如 schtasks 的报错文本）
pub fn decode_oem(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    unsafe {
        let n = MultiByteToWideChar(1 /* CP_OEMCP */, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        if n <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut w = vec![0u16; n as usize];
        MultiByteToWideChar(1, 0, bytes.as_ptr(), bytes.len() as i32, w.as_mut_ptr(), n);
        String::from_utf16_lossy(&w)
    }
}

/// 模拟 Python 的 `%s` 打印列表：['a', 'b']
pub fn fmt_names(names: &[String]) -> String {
    let body: Vec<String> = names.iter().map(|n| format!("'{}'", n)).collect();
    format!("[{}]", body.join(", "))
}

/// 模拟 Python 的 None / int 打印
pub fn fmt_opt(v: Option<i32>) -> String {
    match v {
        Some(x) => x.to_string(),
        None => "None".to_string(),
    }
}

/// 模拟 Python tuple `(cur, min, max)` / None
pub fn fmt_bright(v: Option<(u32, u32, u32)>) -> String {
    match v {
        Some((c, mn, mx)) => format!("({}, {}, {})", c, mn, mx),
        None => "None".to_string(),
    }
}

/// MessageBox 便捷封装
pub fn message_box(hwnd: HWND, text: &str, caption: &str, flags: u32) {
    let t = wide(text);
    let c = wide(caption);
    unsafe {
        MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), flags);
    }
}

// ------------------------- 控制台输出（GUI 子系统下） -------------------------
use std::sync::OnceLock;

enum OutTarget {
    Console(HANDLE),
    File(HANDLE),
    None,
}

static OUT: OnceLock<OutTarget> = OnceLock::new();

fn out_target() -> &'static OutTarget {
    OUT.get_or_init(|| {
        unsafe {
            // 1) 继承的 stdout：重定向到文件/管道
            let h = GetStdHandle(STD_OUTPUT_HANDLE);
            if h != 0 && h != INVALID_HANDLE_VALUE {
                let t = GetFileType(h);
                if t == FILE_TYPE_DISK || t == FILE_TYPE_PIPE {
                    return OutTarget::File(h);
                }
                let mut mode: u32 = 0;
                if GetConsoleMode(h, &mut mode) != 0 {
                    return OutTarget::Console(h);
                }
                if t == 2 {
                    // FILE_TYPE_CHAR 但非控制台：仍尝试 WriteFile
                    return OutTarget::File(h);
                }
            }
            // 2) 附着到父进程控制台
            if AttachConsole(u32::MAX) != 0 {
                let name = wide("CONOUT$");
                let hc = CreateFileW(
                    name.as_ptr(),
                    GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null_mut(),
                    OPEN_EXISTING,
                    0,
                    0,
                );
                if hc != INVALID_HANDLE_VALUE && hc != 0 {
                    return OutTarget::Console(hc);
                }
            }
            OutTarget::None
        }
    })
}

/// 向控制台/重定向文件输出一行文本（带换行）
pub fn con_out(s: &str) {
    let text = format!("{}\n", s);
    match out_target() {
        OutTarget::Console(h) => {
            let w: Vec<u16> = text.encode_utf16().collect();
            let mut written: u32 = 0;
            unsafe {
                WriteConsoleW(*h, w.as_ptr(), w.len() as u32, &mut written, std::ptr::null_mut());
            }
        }
        OutTarget::File(h) => {
            let mut written: u32 = 0;
            unsafe {
                WriteFile(
                    *h,
                    text.as_bytes().as_ptr(),
                    text.len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                );
            }
        }
        OutTarget::None => {}
    }
}