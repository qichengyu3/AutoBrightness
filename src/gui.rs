//! 可爱风原生 Win32 界面（GDI+ 自绘）+ 托盘图标与菜单
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::thread;

use crate::config::{self, Config};
use crate::ddc::{self, DisplayMonitor};
use crate::game;
use crate::logger;
use crate::runtime::{self, DdcState, ManualReq, Shared, Signal, REOPEN_DISPLAY, REOPEN_NONE, REOPEN_POWER};
use crate::win::*;

// ------------------------- GDI+ FFI -------------------------
type GpGraphics = c_void;
type GpBrush = c_void;
type GpPen = c_void;
type GpPath = c_void;
type GpFont = c_void;
type GpFontFamily = c_void;
type GpStringFormat = c_void;
type GpImage = c_void;

#[repr(C)]
struct GdiplusStartupInput {
    version: u32,
    debug_callback: *mut c_void,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GpPointF {
    x: f32,
    y: f32,
}

#[repr(C)]
struct GpRectF {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateFromHDC(hdc: HDC, graphics: *mut *mut GpGraphics) -> i32;
    fn GdipDeleteGraphics(g: *mut GpGraphics) -> i32;
    fn GdipSetSmoothingMode(g: *mut GpGraphics, mode: i32) -> i32;
    fn GdipSetTextRenderingHint(g: *mut GpGraphics, hint: i32) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut *mut GpBrush) -> i32;
    fn GdipDeleteBrush(brush: *mut GpBrush) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut *mut GpPen) -> i32;
    fn GdipSetPenStartCap(pen: *mut GpPen, cap: i32) -> i32;
    fn GdipSetPenEndCap(pen: *mut GpPen, cap: i32) -> i32;
    fn GdipDeletePen(pen: *mut GpPen) -> i32;
    fn GdipCreatePath(fillmode: i32, path: *mut *mut GpPath) -> i32;
    fn GdipAddPathArc(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipAddPathLine2(path: *mut GpPath, pts: *const GpPointF, count: i32) -> i32;
    fn GdipClosePathFigure(path: *mut GpPath) -> i32;
    fn GdipFillPath(g: *mut GpGraphics, brush: *mut GpBrush, path: *mut GpPath) -> i32;
    fn GdipDrawPath(g: *mut GpGraphics, pen: *mut GpPen, path: *mut GpPath) -> i32;
    fn GdipDeletePath(path: *mut GpPath) -> i32;
    fn GdipFillEllipse(g: *mut GpGraphics, brush: *mut GpBrush, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawEllipse(g: *mut GpGraphics, pen: *mut GpPen, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawLine(g: *mut GpGraphics, pen: *mut GpPen, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipFillRectangle(g: *mut GpGraphics, brush: *mut GpBrush, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreateFontFamilyFromName(
        name: *const u16,
        collection: *mut c_void,
        family: *mut *mut GpFontFamily,
    ) -> i32;
    fn GdipGetGenericFontFamilySansSerif(family: *mut *mut GpFontFamily) -> i32;
    fn GdipCreateFont(
        family: *const GpFontFamily,
        em_size: f32,
        style: i32,
        unit: i32,
        font: *mut *mut GpFont,
    ) -> i32;
    #[allow(dead_code)]
    fn GdipDeleteFont(font: *mut GpFont) -> i32;
    #[allow(dead_code)]
    fn GdipDeleteFontFamily(family: *mut GpFontFamily) -> i32;
    fn GdipCreateStringFormat(attrs: i32, lang: u16, fmt: *mut *mut GpStringFormat) -> i32;
    fn GdipSetStringFormatAlign(fmt: *mut GpStringFormat, align: i32) -> i32;
    fn GdipSetStringFormatLineAlign(fmt: *mut GpStringFormat, align: i32) -> i32;
    fn GdipSetStringFormatFlags(fmt: *mut GpStringFormat, flags: i32) -> i32;
    fn GdipDeleteStringFormat(fmt: *mut GpStringFormat) -> i32;
    fn GdipDrawString(
        g: *mut GpGraphics,
        s: *const u16,
        len: i32,
        font: *const GpFont,
        rect: *const GpRectF,
        fmt: *const GpStringFormat,
        brush: *const GpBrush,
    ) -> i32;
    fn GdipCreateBitmapFromScan0(
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        scan0: *const u8,
        bitmap: *mut *mut GpImage,
    ) -> i32;
    fn GdipDisposeImage(image: *mut GpImage) -> i32;
    fn GdipDrawImageRectI(g: *mut GpGraphics, image: *mut GpImage, x: i32, y: i32, width: i32, height: i32) -> i32;
    fn GdipSetInterpolationMode(g: *mut GpGraphics, mode: i32) -> i32;
}

// ------------------------- 配色 -------------------------
const BG: u32 = 0xFFFFF3F7;
const BG_MASK: u32 = 0x96000000 | (BG & 0x00FFFFFF); // 背景遮罩：淡粉色、约 59% 不透明（照片清晰透出）
const CARD: u32 = 0xD4FFFFFF; // 卡片：白色但略透明（照片在卡片下也能透一点）
const CARD_LINE: u32 = 0xFFFFD6E3;
const PINK: u32 = 0xFFFF6F91;
const PINK_DEEP: u32 = 0xFFE85D82;
const TRACK: u32 = 0xFFFFE4EC;
const TEXT: u32 = 0xFF6B4A5B;
const MUTED: u32 = 0xFFB994A6;
const FAINT: u32 = 0xFFD4B3C2;
// 照片背景上用的深一点的分级文字色（页头副标题 / 底部两行）
const MUTED_PHOTO: u32 = 0xFF8E6B7C;
const FAINT_PHOTO: u32 = 0xFF9E7A8B;
const TOGGLE_ON: u32 = 0xFFFF9DBB;
const TOGGLE_OFF: u32 = 0xFFEADFE5;
const BTN_LINE: u32 = 0xFFFFB9CE;
const HEART2: u32 = 0xFFFFE1EB;
const WHITE: u32 = 0xFFFFFFFF;
const BLACK: u32 = 0xFF000000;

// ------------------------- 布局常量（逻辑坐标，420×676） -------------------------
const WIN_W: f64 = 420.0;
const WIN_H: f64 = 676.0;
const R_CARD: f64 = 14.0;
const R_BTN: f64 = 8.0;
const TOGGLE_CX: f64 = 362.0;
const TOGGLE_Y1: f64 = 503.0;
const TOGGLE_Y2: f64 = 535.0;
const TOGGLE_Y3: f64 = 567.0;
const WND_STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
// 底部一行：游戏名单文字 + 重新扫描按钮；最下方提示文字
const RESCAN_X1: f64 = 306.0;
const RESCAN_Y1: f64 = 603.0;
const RESCAN_X2: f64 = 390.0;
const RESCAN_Y2: f64 = 631.0;
const BOTTOM_Y: f64 = 617.0;
const FOOTER_Y: f64 = 654.0;

// ------------------------- 字体缓存 -------------------------
#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

struct Fonts {
    families: RefCell<HashMap<String, usize>>,
    fonts: RefCell<HashMap<(String, u32, bool), usize>>,
}

impl Fonts {
    fn new() -> Fonts {
        Fonts {
            families: RefCell::new(HashMap::new()),
            fonts: RefCell::new(HashMap::new()),
        }
    }

    fn family(&self, name: &str) -> usize {
        if let Some(&f) = self.families.borrow().get(name) {
            if f != 0 {
                return f;
            }
        }
        let mut fam: *mut GpFontFamily = null_mut();
        let w = wide(name);
        unsafe {
            GdipCreateFontFamilyFromName(w.as_ptr(), null_mut(), &mut fam);
        }
        if fam.is_null() {
            for alt in ["Microsoft YaHei", "Segoe UI"] {
                if alt == name {
                    continue;
                }
                let w2 = wide(alt);
                unsafe {
                    GdipCreateFontFamilyFromName(w2.as_ptr(), null_mut(), &mut fam);
                }
                if !fam.is_null() {
                    break;
                }
            }
        }
        if fam.is_null() {
            unsafe {
                GdipGetGenericFontFamilySansSerif(&mut fam);
            }
        }
        let v = fam as usize;
        self.families.borrow_mut().insert(name.to_string(), v);
        v
    }

    fn font(&self, family: &str, em_px: f32, bold: bool) -> usize {
        let key = (family.to_string(), (em_px * 10.0).round() as u32, bold);
        if let Some(&f) = self.fonts.borrow().get(&key) {
            if f != 0 {
                return f;
            }
        }
        let fam = self.family(family);
        let mut font: *mut GpFont = null_mut();
        unsafe {
            GdipCreateFont(fam as *const GpFontFamily, em_px, if bold { 1 } else { 0 }, 2, &mut font);
        }
        let v = font as usize;
        self.fonts.borrow_mut().insert(key, v);
        v
    }
}

// ------------------------- 画布封装 -------------------------
struct Canvas<'a> {
    g: *mut GpGraphics,
    scale: f32,
    fonts: &'a Fonts,
}

impl<'a> Canvas<'a> {
    unsafe fn new(hdc: HDC, scale: f32, fonts: &'a Fonts) -> Option<Canvas<'a>> {
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(hdc, &mut g) != 0 || g.is_null() {
            return None;
        }
        GdipSetSmoothingMode(g, 4); // AntiAlias
        GdipSetTextRenderingHint(g, 4); // AntiAlias
        Some(Canvas { g, scale, fonts })
    }

    fn px(&self, v: f64) -> f32 {
        (v * self.scale as f64) as f32
    }

    fn fill_rect(&self, x: f64, y: f64, w: f64, h: f64, color: u32) {
        unsafe {
            let mut b: *mut GpBrush = null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipFillRectangle(self.g, b, self.px(x), self.px(y), self.px(w), self.px(h));
            GdipDeleteBrush(b);
        }
    }

    fn round_rect_path(&self, x1: f64, y1: f64, x2: f64, y2: f64, r: f64) -> *mut GpPath {
        unsafe {
            let mut p: *mut GpPath = null_mut();
            GdipCreatePath(0, &mut p);
            let x1 = self.px(x1);
            let y1 = self.px(y1);
            let x2 = self.px(x2);
            let y2 = self.px(y2);
            let d = self.px(r) * 2.0;
            GdipAddPathArc(p, x1, y1, d, d, 180.0, 90.0);
            GdipAddPathArc(p, x2 - d, y1, d, d, 270.0, 90.0);
            GdipAddPathArc(p, x2 - d, y2 - d, d, d, 0.0, 90.0);
            GdipAddPathArc(p, x1, y2 - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(p);
            p
        }
    }

    /// 圆角矩形：填充 + 描边
    #[allow(clippy::too_many_arguments)]
    fn round_rect(&self, x1: f64, y1: f64, x2: f64, y2: f64, r: f64, fill: u32, line: u32, line_w: f64) {
        unsafe {
            let p = self.round_rect_path(x1, y1, x2, y2, r);
            let mut b: *mut GpBrush = null_mut();
            GdipCreateSolidFill(fill, &mut b);
            GdipFillPath(self.g, b, p);
            GdipDeleteBrush(b);
            if line_w > 0.0 {
                let mut pen: *mut GpPen = null_mut();
                GdipCreatePen1(line, self.px(line_w), 2, &mut pen);
                GdipDrawPath(self.g, pen, p);
                GdipDeletePen(pen);
            }
            GdipDeletePath(p);
        }
    }

    fn fill_poly(&self, pts: &[(f64, f64)], color: u32) {
        if pts.len() < 3 {
            return;
        }
        unsafe {
            let v: Vec<GpPointF> = pts
                .iter()
                .map(|&(x, y)| GpPointF {
                    x: self.px(x),
                    y: self.px(y),
                })
                .collect();
            let mut p: *mut GpPath = null_mut();
            GdipCreatePath(0, &mut p);
            GdipAddPathLine2(p, v.as_ptr(), v.len() as i32);
            GdipClosePathFigure(p);
            let mut b: *mut GpBrush = null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipFillPath(self.g, b, p);
            GdipDeleteBrush(b);
            GdipDeletePath(p);
        }
    }

    fn heart(&self, cx: f64, cy: f64, s: f64, color: u32) {
        let mut pts = Vec::with_capacity(48);
        for i in 0..48 {
            let t = 2.0 * std::f64::consts::PI * i as f64 / 48.0;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            pts.push((cx + x * s, cy - y * s));
        }
        self.fill_poly(&pts, color);
    }

    fn line_round(&self, x1: f64, y1: f64, x2: f64, y2: f64, width: f64, color: u32) {
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            GdipCreatePen1(color, self.px(width), 2, &mut pen);
            GdipSetPenStartCap(pen, 2); // Round
            GdipSetPenEndCap(pen, 2);
            GdipDrawLine(self.g, pen, self.px(x1), self.px(y1), self.px(x2), self.px(y2));
            GdipDeletePen(pen);
        }
    }

    fn fill_circle(&self, cx: f64, cy: f64, r: f64, color: u32) {
        unsafe {
            let mut b: *mut GpBrush = null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipFillEllipse(self.g, b, self.px(cx - r), self.px(cy - r), self.px(2.0 * r), self.px(2.0 * r));
            GdipDeleteBrush(b);
        }
    }

    /// 椭圆填充（rx/ry 可不等）
    fn fill_oval(&self, cx: f64, cy: f64, rx: f64, ry: f64, color: u32) {
        unsafe {
            let mut b: *mut GpBrush = null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipFillEllipse(self.g, b, self.px(cx - rx), self.px(cy - ry), self.px(2.0 * rx), self.px(2.0 * ry));
            GdipDeleteBrush(b);
        }
    }

    /// 旋转椭圆（用多边形近似，用于熊猫黑眼圈/爪印/竹叶）
    fn fill_rot_ellipse(&self, cx: f64, cy: f64, rx: f64, ry: f64, angle_deg: f64, color: u32) {
        let a = angle_deg.to_radians();
        let (sa, ca) = (a.sin(), a.cos());
        let mut pts = Vec::with_capacity(24);
        for i in 0..24 {
            let t = 2.0 * std::f64::consts::PI * i as f64 / 24.0;
            let x = rx * t.cos();
            let y = ry * t.sin();
            pts.push((cx + x * ca - y * sa, cy + x * sa + y * ca));
        }
        self.fill_poly(&pts, color);
    }

    /// 绘制内嵌的 RGBA 图像（BGRA 像素，带透明），x/y/w/h 为逻辑坐标
    #[allow(clippy::too_many_arguments)]
    fn photo(&self, bytes: &[u8], src_w: i32, src_h: i32, x: f64, y: f64, w: f64, h: f64) {
        unsafe {
            let mut img: *mut GpImage = null_mut();
            // PixelFormat32bppARGB = 0x0026200A
            if GdipCreateBitmapFromScan0(src_w, src_h, src_w * 4, 0x0026200A, bytes.as_ptr(), &mut img) != 0
                || img.is_null()
            {
                return;
            }
            GdipSetInterpolationMode(self.g, 7); // HighQualityBicubic
            GdipDrawImageRectI(
                self.g,
                img,
                self.px(x).round() as i32,
                self.px(y).round() as i32,
                self.px(w).round() as i32,
                self.px(h).round() as i32,
            );
            GdipDisposeImage(img);
        }
    }

    fn stroke_circle(&self, cx: f64, cy: f64, r: f64, width: f64, color: u32) {
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            GdipCreatePen1(color, self.px(width), 2, &mut pen);
            GdipDrawEllipse(self.g, pen, self.px(cx - r), self.px(cy - r), self.px(2.0 * r), self.px(2.0 * r));
            GdipDeletePen(pen);
        }
    }

    /// 绘制单行文字；x/y 为锚点（左/中/右 + 垂直居中），pt 为磅值
    #[allow(clippy::too_many_arguments)]
    fn text(&self, s: &str, x: f64, y: f64, align: Align, emoji: bool, pt: f64, bold: bool, color: u32) {
        if s.is_empty() {
            return;
        }
        let em_px = (pt * (96.0 / 72.0) * self.scale as f64) as f32;
        let fam = if emoji { "Segoe UI Emoji" } else { "Microsoft YaHei UI" };
        let font = self.fonts.font(fam, em_px, bold);
        if font == 0 {
            return;
        }
        let w16: Vec<u16> = s.encode_utf16().collect();
        let h = em_px * 2.4;
        let w = 720.0 * self.scale;
        let (rx, align_code) = match align {
            Align::Left => (self.px(x), 0),
            Align::Center => (self.px(x) - w / 2.0, 1),
            Align::Right => (self.px(x) - w, 2),
        };
        let rect = GpRectF {
            x: rx,
            y: self.px(y) - h / 2.0,
            width: w,
            height: h,
        };
        unsafe {
            let mut fmt: *mut GpStringFormat = null_mut();
            if GdipCreateStringFormat(0, 0, &mut fmt) != 0 {
                return;
            }
            GdipSetStringFormatAlign(fmt, align_code);
            GdipSetStringFormatLineAlign(fmt, 1); // Center
            GdipSetStringFormatFlags(fmt, 0x5000); // NoWrap | NoClip
            let mut br: *mut GpBrush = null_mut();
            GdipCreateSolidFill(color, &mut br);
            GdipDrawString(
                self.g,
                w16.as_ptr(),
                w16.len() as i32,
                font as *const GpFont,
                &rect,
                fmt,
                br,
            );
            GdipDeleteBrush(br);
            GdipDeleteStringFormat(fmt);
        }
    }
}

impl<'a> Drop for Canvas<'a> {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
        }
    }
}

// 全局快捷键 ID：在独占全屏游戏中不切窗即可 ±5% 调光
const HOTKEY_BRIGHT_UP: i32 = 1;
const HOTKEY_BRIGHT_DOWN: i32 = 2;

// ------------------------- 滑块 / 标签 -------------------------
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SliderKind {
    Manual,
    Idle,
    Game,
    Fade,
}

/// 调整配置滑块后是否需要立刻触发 `force_apply`：
/// 仅当调整的正是当前所处状态对应的亮度档位时立即生效，避免改平时/过渡时长时串扰游戏亮度或击穿 3 秒防抖。
fn should_apply_slider_edit(kind: SliderKind, in_game: bool) -> bool {
    match kind {
        SliderKind::Idle => !in_game,
        SliderKind::Game => in_game,
        SliderKind::Fade | SliderKind::Manual => false,
    }
}

/// 游戏中（且开启自动切换）通过手动滑块/滚轮/快捷键调光时，是否自动同步保存为新的「游戏亮度」
fn should_sync_manual_to_game_cfg(auto_enabled: bool, in_game: bool) -> bool {
    auto_enabled && in_game
}

struct Slider {
    kind: SliderKind,
    cy: f64,
    x0: f64,
    x1: f64,
    from: f64,
    to: f64,
    snap: f64,
    value: f64,
    value_x: f64,
}

impl Slider {
    #[allow(clippy::too_many_arguments)]
    fn new(kind: SliderKind, cy: f64, x0: f64, x1: f64, from: f64, to: f64, snap: f64, value: f64, value_x: f64) -> Slider {
        let mut s = Slider { kind, cy, x0, x1, from, to, snap, value, value_x };
        s.value = s.snap_value(value);
        s
    }

    fn snap_value(&self, v: f64) -> f64 {
        let v = v.clamp(self.from, self.to);
        let v = config::py_round(v / self.snap) * self.snap;
        v.clamp(self.from, self.to)
    }

    fn set_x(&mut self, x: f64) {
        let t = ((x - self.x0) / (self.x1 - self.x0)).clamp(0.0, 1.0);
        self.value = self.snap_value(self.from + t * (self.to - self.from));
    }

    fn set_value(&mut self, v: f64) {
        self.value = self.snap_value(v);
    }

    fn hit(&self, x: f64, y: f64) -> bool {
        (self.x0 - 14.0) <= x && x <= (self.x1 + 14.0) && (y - self.cy).abs() <= 18.0
    }

    fn pos_x(&self) -> f64 {
        let t = (self.value - self.from) / (self.to - self.from);
        self.x0 + t * (self.x1 - self.x0)
    }

    fn fmt_val(&self) -> String {
        match self.kind {
            SliderKind::Fade => format!("{:.1}s", self.value),
            _ => format!("{}%", config::py_round(self.value) as i32),
        }
    }
}

#[derive(Clone, Default)]
struct Labels {
    state_line: String,
    sub_line: String,
    note_line: String,
    emoji: String,
    names_line: String,
    rescan_label: String,
}

// ------------------------- 应用状态 -------------------------
pub struct App {
    shared: Arc<Shared>,
    hwnd: HWND,
    scale: f32,
    fonts: Fonts,
    manual: Slider,
    idle: Slider,
    game_s: Slider,
    fade: Slider,
    auto_on: bool,
    autostart_on: bool,
    fullscreen_on: bool,
    drag: Option<SliderKind>,
    hover: bool,
    labels: Labels,
    key: String,
    hand_cursor: HCURSOR,
    arrow_cursor: HCURSOR,
    tray_icons: [HICON; 3],
    tray_mode: u8,
    tray_tip: String,
    tray_added: bool,
    tray_ok: bool,
    tray_enabled: bool,
    tray_notified: bool,
    taskbar_created_msg: u32,
    quit_done: bool,
}

impl App {
    fn new(
        shared: Arc<Shared>,
        scale: f32,
        hand_cursor: HCURSOR,
        arrow_cursor: HCURSOR,
        tray_icons: [HICON; 3],
    ) -> App {
        let cfg = shared.cfg.lock().unwrap().clone();
        let cur = *shared.current.lock().unwrap();
        let manual_init = cur.unwrap_or(50) as f64;
        let labels = Labels {
            state_line: "初始化…".to_string(),
            sub_line: String::new(),
            note_line: String::new(),
            emoji: String::new(),
            names_line: String::new(),
            rescan_label: "重新扫描".to_string(),
        };
        let taskbar_created_msg = unsafe {
            let msg_name = wide("TaskbarCreated");
            RegisterWindowMessageW(msg_name.as_ptr())
        };
        let tray_enabled = std::env::var_os("AUTOBRIGHTNESS_NO_TRAY").is_none();
        App {
            shared,
            hwnd: 0,
            scale,
            fonts: Fonts::new(),
            manual: Slider::new(SliderKind::Manual, 268.0, 58.0, 330.0, 0.0, 100.0, 1.0, manual_init, 390.0),
            idle: Slider::new(SliderKind::Idle, 372.0, 126.0, 330.0, 0.0, 100.0, 1.0, cfg.bright_idle as f64, 390.0),
            game_s: Slider::new(SliderKind::Game, 408.0, 126.0, 330.0, 0.0, 100.0, 1.0, cfg.bright_game as f64, 390.0),
            fade: Slider::new(SliderKind::Fade, 444.0, 126.0, 330.0, 0.0, 5.0, 0.1, cfg.fade_seconds, 390.0),
            auto_on: cfg.auto_enabled,
            autostart_on: config::is_autostart(),
            fullscreen_on: cfg.fullscreen_as_game,
            drag: None,
            hover: false,
            labels,
            key: String::new(),
            hand_cursor,
            arrow_cursor,
            tray_icons,
            tray_mode: 255,
            tray_tip: String::new(),
            tray_added: false,
            tray_ok: false,
            tray_enabled,
            tray_notified: false,
            taskbar_created_msg,
            quit_done: false,
        }
    }

    fn invalidate(&self) {
        if self.hwnd != 0 {
            unsafe {
                InvalidateRect(self.hwnd, null(), 0);
            }
        }
    }

    fn slider(&self, k: SliderKind) -> &Slider {
        match k {
            SliderKind::Manual => &self.manual,
            SliderKind::Idle => &self.idle,
            SliderKind::Game => &self.game_s,
            SliderKind::Fade => &self.fade,
        }
    }

    fn slider_mut(&mut self, k: SliderKind) -> &mut Slider {
        match k {
            SliderKind::Manual => &mut self.manual,
            SliderKind::Idle => &mut self.idle,
            SliderKind::Game => &mut self.game_s,
            SliderKind::Fade => &mut self.fade,
        }
    }

    // ---------- 刷新标签 ----------
    fn refresh(&mut self) {
        let cur = *self.shared.current.lock().unwrap();
        let cfg = self.shared.cfg.lock().unwrap().clone();
        let in_game = self.shared.in_game.load(SeqCst);
        let proc = self.shared.proc_name.lock().unwrap().clone();
        let why = self.shared.why.lock().unwrap().clone();
        let names = *self.shared.names.lock().unwrap();
        let supported = self.shared.supported.load(SeqCst);
        let auto_on = cfg.auto_enabled;
        self.auto_on = auto_on;
        let fullscreen_on = cfg.fullscreen_as_game;
        self.fullscreen_on = fullscreen_on;

        let cur_s = match cur {
            Some(c) => format!("{}%", c),
            None => "—".to_string(),
        };
        let (state_line, emoji) = if !auto_on {
            ("已暂停自动切换 💤".to_string(), "😴".to_string())
        } else if in_game {
            (format!("游戏中 · {}", cur_s), "🎮".to_string())
        } else {
            (format!("平时 · {}", cur_s), "🐼".to_string())
        };

        let mut sub = format!("当前亮度 {}", cur_s);
        if !proc.is_empty() {
            sub.push_str(&format!(" · 前台 {}（{}）", proc, why));
        }

        let mut note = if auto_on {
            format!("自动切换已开启 · 每 {:.0} 秒看看你在干嘛", cfg.poll_interval)
        } else {
            "自动切换已暂停 · 在下面重新打开它吧".to_string()
        };
        if !supported {
            note.push_str(" · 该显示器可能不支持 DDC/CI");
        }

        let names_line = format!("游戏名单：Steam {} 个 · 手动 {} 个", names.0, names.1);
        let scanning = self.shared.scan_running.load(SeqCst);
        let rescan_label = if scanning { "扫描中…" } else { "重新扫描" };

        // 手动滑块跟随当前亮度（没在拖动时）
        if self.drag.is_none() {
            if let Some(c) = cur {
                if (self.manual.value - c as f64).abs() > 0.49 {
                    self.manual.set_value(c as f64);
                }
            }
        }

        // 托盘状态：图标颜色 + tooltip（平时/游戏/暂停）
        let tray_mode: u8 = if !auto_on {
            2
        } else if in_game {
            1
        } else {
            0
        };
        let tray_tip = if !auto_on {
            "花花自动亮度宝贝 · 已暂停".to_string()
        } else {
            format!(
                "花花自动亮度宝贝 · {} {}",
                if in_game { "游戏" } else { "平时" },
                cur_s
            )
        };
        if self.tray_added && (tray_mode != self.tray_mode || tray_tip != self.tray_tip) {
            self.update_tray(tray_mode, &tray_tip);
        }

        let labels = Labels {
            state_line,
            sub_line: sub,
            note_line: note,
            emoji,
            names_line,
            rescan_label: rescan_label.to_string(),
        };

        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{:.2}|{:.2}|{:.2}|{:.2}",
            labels.state_line,
            labels.sub_line,
            labels.note_line,
            labels.emoji,
            labels.names_line,
            labels.rescan_label,
            auto_on,
            self.autostart_on,
            fullscreen_on,
            self.manual.value,
            self.idle.value,
            self.game_s.value,
            self.fade.value
        );
        self.labels = labels;
        if key != self.key {
            self.key = key;
            self.invalidate();
        }
    }

    fn tick(&mut self) {
        self.refresh();
    }

    // ---------- 绘制 ----------
    fn on_paint(&mut self) {
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            if hdc == 0 {
                return;
            }
            let mut rc = RECT::default();
            GetClientRect(self.hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old = SelectObject(mem, bmp);
            if let Some(cv) = Canvas::new(mem, self.scale, &self.fonts) {
                self.paint(&cv);
            }
            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
            EndPaint(self.hwnd, &ps);
        }
    }

    fn paint(&self, cv: &Canvas) {
        // 背景：熊猫照片铺满窗口，叠一层淡粉半透明遮罩（照片稍微透出来）
        cv.photo(BG_PHOTO, BG_PHOTO_W, BG_PHOTO_H, 0.0, 0.0, WIN_W, WIN_H);
        cv.fill_rect(0.0, 0.0, WIN_W, WIN_H, BG_MASK);
        // 顶部渐变遮罩：标题/副标题区域更亮一些，保证可读
        for i in 0..5u32 {
            let y0 = i as f64 * 14.0;
            let alpha = (5 - i as i32).max(0) as u32 * 24;
            let c = (alpha << 24) | (BG & 0x00FFFFFF);
            cv.fill_rect(0.0, y0, WIN_W, 14.0, c);
        }
        // 底部渐变遮罩：越靠下越不透明，保证最下方两行文字在照片上清晰可读
        for i in 0..8u32 {
            let y0 = 556.0 + i as f64 * 15.0;
            let alpha = (i + 1) * 22;
            let c = (alpha << 24) | (BG & 0x00FFFFFF);
            cv.fill_rect(0.0, y0, WIN_W, 15.0, c);
        }

        // 背景装饰：左上是两枚粉色爪印，右侧爱心 + 小竹子
        paw_print(cv, 56.0, 40.0, 1.15, PAW_PINK);
        paw_print(cv, 88.0, 58.0, 0.78, PAW_PINK);
        cv.heart(375.0, 24.0, 0.42, HEART2);
        bamboo_sprig(cv, 342.0, 50.0);

        // 标题
        cv.text("花花自动亮度宝贝", 210.0, 30.0, Align::Center, false, 17.0, true, PINK);
        cv.text("打游戏亮一点 · 平时暗一点 · 保护眼睛呀", 210.0, 56.0, Align::Center, false, 9.0, false, MUTED_PHOTO);

        // 卡片
        cv.round_rect(16.0, 76.0, 404.0, 194.0, R_CARD, CARD, CARD_LINE, 2.0);
        cv.round_rect(16.0, 206.0, 404.0, 298.0, R_CARD, CARD, CARD_LINE, 2.0);
        cv.round_rect(16.0, 310.0, 404.0, 468.0, R_CARD, CARD, CARD_LINE, 2.0);
        cv.round_rect(16.0, 480.0, 404.0, 588.0, R_CARD, CARD, CARD_LINE, 2.0);

        // 状态卡片
        cv.text(&self.labels.state_line, 36.0, 108.0, Align::Left, false, 14.0, true, PINK);
        cv.text(&self.labels.sub_line, 36.0, 138.0, Align::Left, false, 9.0, false, MUTED);
        cv.text(&self.labels.note_line, 36.0, 168.0, Align::Left, false, 8.0, false, FAINT);
        cv.text(&self.labels.emoji, 358.0, 122.0, Align::Center, true, 24.0, false, BLACK);

        // 手动亮度卡片
        cv.text("☀️", 36.0, 227.0, Align::Left, true, 11.0, false, BLACK);
        cv.text("当前亮度", 62.0, 227.0, Align::Left, false, 10.0, true, TEXT);
        cv.text("游戏中自动记住 · Ctrl+Alt+↑↓", 390.0, 228.0, Align::Right, false, 8.0, false, FAINT);
        draw_slider(cv, &self.manual);

        // 自动规则卡片
        cv.text("🎀", 36.0, 331.0, Align::Left, true, 11.0, false, BLACK);
        cv.text("自动规则", 62.0, 331.0, Align::Left, false, 10.0, true, TEXT);
        for (cy, emo, name, s) in [
            (372.0, "🐼", "平时亮度", &self.idle),
            (408.0, "🎮", "游戏亮度", &self.game_s),
            (444.0, "💫", "过渡时长", &self.fade),
        ] {
            cv.text(emo, 36.0, cy, Align::Left, true, 10.0, false, BLACK);
            cv.text(name, 58.0, cy, Align::Left, false, 10.0, false, TEXT);
            draw_slider(cv, s);
        }

        // 开关卡片
        cv.text("✨", 36.0, TOGGLE_Y1, Align::Left, true, 10.0, false, BLACK);
        cv.text("启用自动切换", 60.0, TOGGLE_Y1, Align::Left, false, 10.0, false, TEXT);
        draw_toggle(cv, TOGGLE_Y1, self.auto_on);
        cv.text("🚀", 36.0, TOGGLE_Y2, Align::Left, true, 10.0, false, BLACK);
        cv.text("开机自启动（缩到托盘）", 60.0, TOGGLE_Y2, Align::Left, false, 10.0, false, TEXT);
        draw_toggle(cv, TOGGLE_Y2, self.autostart_on);
        cv.text("🖥️", 36.0, TOGGLE_Y3, Align::Left, true, 10.0, false, BLACK);
        cv.text("全屏窗口也算游戏", 60.0, TOGGLE_Y3, Align::Left, false, 10.0, false, TEXT);
        draw_toggle(cv, TOGGLE_Y3, self.fullscreen_on);

        // 底部
        // 左下角连接处的熊猫头像圆贴纸（压在页脚左下角）
        let (pcx, pcy, pr) = (38.0, 648.0, 18.5);
        cv.fill_circle(pcx, pcy, pr + 2.5, WHITE);
        cv.stroke_circle(pcx, pcy, pr + 2.5, 1.6, PANDA_LINE);
        cv.photo(PANDA_PHOTO, PANDA_SRC, PANDA_SRC, pcx - pr, pcy - pr, pr * 2.0, pr * 2.0);
        cv.text(&self.labels.names_line, 34.0, BOTTOM_Y, Align::Left, false, 9.0, false, FAINT_PHOTO);
        cv.round_rect(RESCAN_X1, RESCAN_Y1, RESCAN_X2, RESCAN_Y2, R_BTN, TRACK, BTN_LINE, 1.0);
        cv.text(&self.labels.rescan_label, 348.0, BOTTOM_Y, Align::Center, false, 9.0, true, PINK_DEEP);
        cv.text(
            "配置自动保存 · 手动名单 games.txt · 日志 auto_brightness.log",
            226.0,
            FOOTER_Y,
            Align::Center,
            false,
            8.0,
            false,
            FAINT_PHOTO,
        );
    }

    // ---------- 鼠标交互 ----------
    fn hit_any(&self, x: f64, y: f64) -> bool {
        if [SliderKind::Manual, SliderKind::Idle, SliderKind::Game, SliderKind::Fade]
            .iter()
            .any(|&k| self.slider(k).hit(x, y))
        {
            return true;
        }
        if (24.0..=398.0).contains(&x)
            && ((y - TOGGLE_Y1).abs() <= 17.0 || (y - TOGGLE_Y2).abs() <= 17.0 || (y - TOGGLE_Y3).abs() <= 17.0)
        {
            return true;
        }
        in_rect(x, y, RESCAN_X1, RESCAN_Y1, RESCAN_X2, RESCAN_Y2)
    }

    fn on_press(&mut self, x: f64, y: f64) {
        for k in [SliderKind::Manual, SliderKind::Idle, SliderKind::Game, SliderKind::Fade] {
            if self.slider(k).hit(x, y) {
                self.drag = Some(k);
                if matches!(k, SliderKind::Manual) {
                    // 开始新一轮手动拖动时立即打断尚未结束的旧渐变，防止旧值反写 UI
                    self.shared.manual_gen.fetch_add(1, SeqCst);
                }
                if self.hwnd != 0 {
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                }
                self.slider_mut(k).set_x(x);
                self.invalidate();
                return;
            }
        }
        if (24.0..=398.0).contains(&x) && (y - TOGGLE_Y1).abs() <= 17.0 {
            self.toggle_auto();
            return;
        }
        if (24.0..=398.0).contains(&x) && (y - TOGGLE_Y2).abs() <= 17.0 {
            self.toggle_autostart();
            return;
        }
        if (24.0..=398.0).contains(&x) && (y - TOGGLE_Y3).abs() <= 17.0 {
            self.toggle_fullscreen();
            return;
        }
        if in_rect(x, y, RESCAN_X1, RESCAN_Y1, RESCAN_X2, RESCAN_Y2) {
            self.do_rescan();
        }
    }

    fn on_motion(&mut self, x: f64, y: f64) {
        if let Some(k) = self.drag {
            self.slider_mut(k).set_x(x);
            self.invalidate();
            return;
        }
        let hover = self.hit_any(x, y);
        if hover != self.hover {
            self.hover = hover;
            unsafe {
                SetCursor(if hover { self.hand_cursor } else { self.arrow_cursor });
            }
        }
    }

    fn finish_drag(&mut self, release_capture: bool) {
        if let Some(k) = self.drag.take() {
            if release_capture && self.hwnd != 0 {
                unsafe {
                    ReleaseCapture();
                }
            }
            let v = self.slider(k).value;
            match k {
                SliderKind::Manual => {
                    let pct = config::py_round(v) as i32;
                    self.sync_game_brightness_if_in_game(pct);
                    let gen = self.shared.manual_gen.fetch_add(1, SeqCst) + 1;
                    *self.shared.current.lock().unwrap() = Some(pct);
                    *self.shared.manual_slot.lock().unwrap() = Some(ManualReq {
                        pct,
                        immediate: false,
                        gen,
                    });
                    self.shared.manual_cv.notify_one();
                }
                SliderKind::Idle => {
                    let apply_now = should_apply_slider_edit(SliderKind::Idle, self.shared.in_game.load(SeqCst));
                    self.set_cfg(|c| c.bright_idle = config::py_round(v) as i32, apply_now);
                }
                SliderKind::Game => {
                    let apply_now = should_apply_slider_edit(SliderKind::Game, self.shared.in_game.load(SeqCst));
                    self.set_cfg(|c| c.bright_game = config::py_round(v) as i32, apply_now);
                }
                SliderKind::Fade => {
                    self.set_cfg(|c| c.fade_seconds = (v * 10.0).round() / 10.0, false);
                }
            }
            self.refresh();
            self.invalidate();
        }
    }

    fn on_release(&mut self) {
        self.finish_drag(true);
    }

    // ---------- 控件回调 ----------
    /// 游戏中（自动切换开启时）通过顶部滑块、托盘滚轮或全局快捷键调亮度，
    /// 同步更新并保存为新的「游戏亮度」，下次切回或进入任何游戏都保持这个亮度。
    fn sync_game_brightness_if_in_game(&mut self, pct: i32) {
        let in_game = self.shared.in_game.load(SeqCst);
        let updated = {
            let mut c = self.shared.cfg.lock().unwrap();
            if should_sync_manual_to_game_cfg(c.auto_enabled, in_game) && c.bright_game != pct {
                c.bright_game = pct;
                config::save_config(&c);
                true
            } else {
                false
            }
        };
        if updated {
            self.game_s.set_value(pct as f64);
            logger::info(format!("游戏中调光同步保存为默认游戏亮度: {}%", pct));
        }
    }

    fn set_cfg(&mut self, f: impl FnOnce(&mut Config), apply_now: bool) {
        {
            let mut c = self.shared.cfg.lock().unwrap();
            f(&mut c);
            config::save_config(&c);
        }
        if apply_now {
            self.shared.force_apply.store(true, SeqCst);
            self.shared.wake.set();
        }
    }

    fn toggle_auto(&mut self) {
        let new_val = !self.auto_on;
        self.auto_on = new_val;
        {
            let mut c = self.shared.cfg.lock().unwrap();
            c.auto_enabled = new_val;
            config::save_config(&c);
        }
        logger::info(format!("自动切换 {}", if new_val { "开启" } else { "关闭" }));
        if new_val {
            self.shared.force_apply.store(true, SeqCst);
            self.shared.wake.set();
        }
        self.refresh();
        self.invalidate();
    }

    fn toggle_autostart(&mut self) {
        let new_val = !self.autostart_on;
        match config::set_autostart(new_val) {
            Ok(()) => {
                self.autostart_on = new_val;
                logger::info(format!("开机自启动 {}", if new_val { "开启" } else { "关闭" }));
            }
            Err(e) => {
                let msg = format!("写入开机自启动失败：\n{}", e);
                message_box(self.hwnd, &msg, "花花自动亮度宝贝", MB_OK | MB_ICONERROR);
            }
        }
        self.refresh();
        self.invalidate();
    }

    fn toggle_fullscreen(&mut self) {
        let new_val = !self.fullscreen_on;
        self.fullscreen_on = new_val;
        {
            let mut c = self.shared.cfg.lock().unwrap();
            c.fullscreen_as_game = new_val;
            config::save_config(&c);
        }
        logger::info(format!("全屏也算游戏 {}", if new_val { "开启" } else { "关闭" }));
        // 立即让监控线程按新配置重新判定
        self.shared.wake.set();
        self.refresh();
        self.invalidate();
    }

    fn do_rescan(&mut self) {
        if self.shared.scan_running.swap(true, SeqCst) {
            return;
        }
        let shared = self.shared.clone();
        thread::spawn(move || {
            let s = game::scan_steam_exes();
            let m = game::load_manual_games();
            let ex = game::load_exclude_list();
            let merged = game::merge_game_lists(&s, &m, &ex);
            {
                let mut set = shared.game_set.write().unwrap();
                *set = merged;
            }
            {
                let mut ex_set = shared.exclude_set.write().unwrap();
                *ex_set = ex;
            }
            *shared.names.lock().unwrap() = (s.len(), m.len());
            let n_ex = shared.exclude_set.read().unwrap().len();
            logger::info(format!(
                "重新扫描名单：Steam {}，手动 {}，额外排除 {}",
                s.len(),
                m.len(),
                n_ex
            ));
            shared.scan_running.store(false, SeqCst);
            shared.wake.set();
        });
        self.refresh();
        self.invalidate();
    }

    /// 打开 exclude.txt 供用户编辑（不存在时先写模板）
    fn edit_exclude(&mut self) {
        game::ensure_exclude_file();
        let path = game::exclude_file_path();
        let _ = std::process::Command::new("notepad.exe").arg(&path).spawn();
    }

    // ---------- 窗口 / 托盘 ----------
    fn show_window(&self) {
        unsafe {
            if IsIconic(self.hwnd) != 0 {
                ShowWindow(self.hwnd, SW_RESTORE);
            } else {
                ShowWindow(self.hwnd, SW_SHOW);
            }
            SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
            SetForegroundWindow(self.hwnd);
            SetTimer(self.hwnd, 2, 250, null_mut());
        }
    }

    fn remove_topmost(&self) {
        unsafe {
            KillTimer(self.hwnd, 2);
            SetWindowPos(
                self.hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
            );
        }
    }

    /// 记住当前窗口位置（用户拖动结束 / 隐藏到托盘 / 退出时调用）
    fn save_window_pos(&self) {
        if self.hwnd == 0 {
            return;
        }
        // 最小化时 GetWindowRect 返回的是任务栏图标位置（常见为 -32000），不能当成正常窗口位置保存
        if unsafe { IsIconic(self.hwnd) } != 0 {
            return;
        }
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r);
        }
        if r.right <= r.left || r.bottom <= r.top {
            return;
        }
        let pos = config::WindowPos { x: r.left, y: r.top };
        let mut c = self.shared.cfg.lock().unwrap();
        if c.window_pos == Some(pos) {
            return;
        }
        c.window_pos = Some(pos);
        config::save_config(&c);
    }

    fn on_close(&mut self) {
        // 点 X：隐藏到右下角托盘继续后台运行；托盘不可用时才真正退出
        self.save_window_pos();
        if !self.tray_ok {
            self.quit_app(false);
            return;
        }
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
        logger::info("隐藏到托盘");
        if !self.tray_notified {
            self.tray_notified = true;
            self.notify("我缩到右下角托盘啦，点小图标叫我出来～", "花花自动亮度宝贝");
        }
    }

    fn quit_app(&mut self, fast_shutdown: bool) {
        if self.quit_done {
            return;
        }
        self.quit_done = true;
        self.save_window_pos();
        self.shared.stop.store(true, SeqCst);
        self.shared.wake.set();
        self.shared.manual_cv.notify_all();
        if self.hwnd != 0 {
            unsafe {
                UnregisterHotKey(self.hwnd, HOTKEY_BRIGHT_UP);
                UnregisterHotKey(self.hwnd, HOTKEY_BRIGHT_DOWN);
            }
        }
        if self.tray_added {
            self.tray_delete();
        }
        {
            let mut ddc = self.shared.ddc.lock().unwrap();
            let pct0 = ddc.initial;
            if let Some(p) = pct0 {
                if fast_shutdown {
                    let _ = ddc.monitor.set_immediate(p);
                } else {
                    ddc.monitor.transition(p, 0.4);
                }
            }
            ddc.monitor.close();
        }
        logger::info("退出");
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }

    fn tray_nid(&self, flags: u32) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid.uFlags = flags;
        nid
    }

    fn tray_add(&mut self) {
        // 测试/降级开关：设置环境变量 AUTOBRIGHTNESS_NO_TRAY 可强制走无托盘分支
        if !self.tray_enabled {
            return;
        }
        let (icon_idx, tip) = resolve_tray_state(self.tray_mode, &self.tray_tip);
        let mut nid = self.tray_nid(NIF_MESSAGE | NIF_ICON | NIF_TIP);
        nid.uCallbackMessage = WM_APP_TRAY;
        nid.hIcon = self.tray_icons[icon_idx];
        copy_wide(&mut nid.szTip, tip);
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
                self.tray_added = true;
                self.tray_ok = true;
                // 切到 VERSION_4 回调格式：能收到滚轮事件与精确事件码
                let mut vn = self.tray_nid(0);
                vn.uTimeoutOrVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &vn);
            } else {
                self.tray_added = false;
                self.tray_ok = false;
                logger::warn("初始化托盘失败，将退回普通窗口模式");
            }
        }
    }

    /// 更新托盘图标（0 平时 / 1 游戏 / 2 暂停）与 tooltip，只在变化时调用
    fn update_tray(&mut self, mode: u8, tip: &str) {
        self.tray_mode = mode;
        self.tray_tip = tip.to_string();
        let mut nid = self.tray_nid(NIF_ICON | NIF_TIP);
        nid.hIcon = self.tray_icons[(mode as usize).min(2)];
        copy_wide(&mut nid.szTip, tip);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// 托盘滚轮调亮度：上滚 +5%、下滚 -5%（与手动亮度同一队列，松一下生效一次）
    fn wheel_adjust(&mut self, delta: i16) {
        if delta == 0 {
            return;
        }
        let step = if delta > 0 { 5 } else { -5 };
        let new_val = {
            let mut c = self.shared.current.lock().unwrap();
            let base = c.unwrap_or(50);
            let nv = (base + step).clamp(0, 100);
            if Some(nv) == *c {
                return;
            }
            *c = Some(nv);
            nv
        };
        self.sync_game_brightness_if_in_game(new_val);
        let gen = self.shared.manual_gen.fetch_add(1, SeqCst) + 1;
        *self.shared.manual_slot.lock().unwrap() = Some(ManualReq {
            pct: new_val,
            immediate: true,
            gen,
        });
        self.shared.manual_cv.notify_one();
        self.refresh();
        self.invalidate();
    }

    fn tray_delete(&mut self) {
        if !self.tray_added {
            return;
        }
        let nid = self.tray_nid(0);
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.tray_added = false;
    }

    fn notify(&self, info: &str, title: &str) {
        let mut nid = self.tray_nid(NIF_INFO);
        copy_wide(&mut nid.szInfo, info);
        copy_wide(&mut nid.szInfoTitle, title);
        nid.dwInfoFlags = NIIF_INFO;
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn on_tray(&mut self, wp: WPARAM, lp: LPARAM) {
        // NOTIFYICON_VERSION_4：LOWORD(lParam) 是事件码；滚轮增量在 HIWORD(wParam)
        let ev = (lp as u32) & 0xFFFF;
        if ev == NIN_SELECT || ev == NIN_KEYSELECT || ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
            self.show_window();
        } else if ev == WM_CONTEXTMENU || ev == WM_RBUTTONUP {
            self.show_tray_menu();
        } else if ev == WM_MOUSEWHEEL {
            let delta = ((wp >> 16) & 0xFFFF) as u16 as i16;
            self.wheel_adjust(delta);
        }
    }

    fn show_tray_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu == 0 {
                return;
            }
            let s_open = wide("打开面板");
            AppendMenuW(menu, MF_STRING, 1, s_open.as_ptr());
            SetMenuDefaultItem(menu, 1, 0);
            let s_excl = wide("编辑排除名单（exclude.txt）");
            AppendMenuW(menu, MF_STRING, 3, s_excl.as_ptr());
            let s_quit = wide("退出");
            AppendMenuW(menu, MF_STRING, 2, s_quit.as_ptr());

            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                null(),
            );
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            match cmd {
                1 => self.show_window(),
                2 => self.quit_app(false),
                3 => self.edit_exclude(),
                _ => {}
            }
        }
    }
}

fn in_rect(x: f64, y: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> bool {
    x >= x1 && x <= x2 && y >= y1 && y <= y2
}

fn draw_slider(cv: &Canvas, s: &Slider) {
    let x = s.pos_x();
    cv.line_round(s.x0, s.cy, s.x1, s.cy, 10.0, TRACK);
    cv.line_round(s.x0, s.cy, x.max(s.x0 + 0.1), s.cy, 10.0, PINK);
    cv.fill_circle(x, s.cy, 10.0, WHITE);
    cv.stroke_circle(x, s.cy, 10.0, 3.0, PINK);
    cv.text(&s.fmt_val(), s.value_x, s.cy, Align::Right, false, 10.0, true, PINK_DEEP);
}

fn draw_toggle(cv: &Canvas, cy: f64, on: bool) {
    let cx = TOGGLE_CX;
    cv.line_round(cx - 13.0, cy, cx + 13.0, cy, 24.0, if on { TOGGLE_ON } else { TOGGLE_OFF });
    let x = cx + if on { 11.0 } else { -11.0 };
    cv.fill_circle(x, cy, 8.0, WHITE);
}

// ------------------------- 熊猫元素（GDI+ 矢量自绘 + 照片贴纸） -------------------------
/// 熊猫头像贴纸：由照片裁切为 128×128 圆形 RGBA（BGRA 原始字节）
const PANDA_PHOTO: &[u8] = include_bytes!("../assets/panda.rgba");
const PANDA_SRC: i32 = 128;
/// 窗口背景：第一张熊猫照片（420×676 裁切，BGRA 原始字节）+ 半透明遮罩
const BG_PHOTO: &[u8] = include_bytes!("../assets/bg_panda.rgba");
const BG_PHOTO_W: i32 = 420;
const BG_PHOTO_H: i32 = 676;
const PANDA_LINE: u32 = 0xFFE3B9C7;
const PAW_PINK: u32 = 0xFFFFB7CC;
const BAMBOO_STEM: u32 = 0xFF8CCB8A;
const BAMBOO_LEAF: u32 = 0xFFA9DDA0;

/// 熊猫爪印：一个大掌垫 + 四个小趾垫
fn paw_print(cv: &Canvas, cx: f64, cy: f64, s: f64, color: u32) {
    cv.fill_oval(cx, cy + 2.6 * s, 3.7 * s, 2.9 * s, color);
    for (dx, dy, ang) in [
        (-4.3, -1.4, -28.0),
        (-1.45, -3.5, -9.0),
        (1.45, -3.5, 9.0),
        (4.3, -1.4, 28.0),
    ] {
        cv.fill_rot_ellipse(cx + dx * s, cy + dy * s, 1.55 * s, 1.95 * s, ang, color);
    }
}

/// 一小枝竹子（标题右侧装饰）
fn bamboo_sprig(cv: &Canvas, x: f64, y: f64) {
    cv.line_round(x, y + 15.0, x + 2.0, y - 11.0, 2.2, BAMBOO_STEM);
    cv.line_round(x + 2.0, y - 11.0, x + 5.0, y - 19.0, 1.8, BAMBOO_STEM);
    cv.fill_rot_ellipse(x + 9.0, y - 18.0, 5.5, 1.9, -28.0, BAMBOO_LEAF);
    cv.fill_rot_ellipse(x + 10.5, y - 9.0, 5.0, 1.8, 12.0, BAMBOO_LEAF);
    cv.fill_rot_ellipse(x - 4.5, y - 12.0, 5.0, 1.8, -58.0, BAMBOO_LEAF);
    cv.fill_rot_ellipse(x + 7.5, y + 2.0, 4.6, 1.7, 22.0, BAMBOO_LEAF);
}

// ------------------------- 窗口过程 -------------------------
fn lparam_xy(lp: LPARAM, scale: f32) -> (f64, f64) {
    let x = ((lp & 0xFFFF) as u16 as i16) as f64 / scale as f64;
    let y = (((lp >> 16) & 0xFFFF) as u16 as i16) as f64 / scale as f64;
    (x, y)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lp as *const CREATESTRUCTW;
        let p = (*cs).lpCreateParams;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, p as isize);
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *ptr;
    match msg {
        WM_PAINT => {
            app.on_paint();
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp, app.scale);
            app.on_press(x, y);
            0
        }
        WM_MOUSEMOVE => {
            if app.drag.is_some() && (wp & MK_LBUTTON) == 0 {
                app.finish_drag(true);
            }
            let (x, y) = lparam_xy(lp, app.scale);
            app.on_motion(x, y);
            0
        }
        WM_LBUTTONUP | WM_NCLBUTTONUP => {
            app.on_release();
            0
        }
        WM_CAPTURECHANGED => {
            app.finish_drag(false);
            0
        }
        WM_SETCURSOR => {
            if ((lp as u32) & 0xFFFF) == 1 && (app.hover || app.drag.is_some()) {
                SetCursor(app.hand_cursor);
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_TIMER => {
            match wp {
                1 => app.tick(),
                2 => app.remove_topmost(),
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            app.on_close();
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wp != 0 {
                app.quit_app(true);
            }
            0
        }
        WM_HOTKEY => {
            match wp as i32 {
                HOTKEY_BRIGHT_UP => app.wheel_adjust(1),
                HOTKEY_BRIGHT_DOWN => app.wheel_adjust(-1),
                _ => {}
            }
            0
        }
        // 用户拖动窗口结束：记住位置
        WM_EXITSIZEMOVE => {
            app.save_window_pos();
            0
        }
        WM_APP_TRAY => {
            app.on_tray(wp, lp);
            0
        }
        WM_APP_SHOW => {
            app.show_window();
            0
        }
        WM_DISPLAYCHANGE => {
            // 仅在当前无更高优先级的电源唤醒标记时标记显示检查
            let _ = app.shared.ddc_reopen.compare_exchange(
                REOPEN_NONE,
                REOPEN_DISPLAY,
                SeqCst,
                SeqCst,
            );
            app.shared.wake.set();
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_POWERBROADCAST => {
            if wp == PBT_APMRESUMEAUTOMATIC || wp == PBT_APMRESUMESUSPEND {
                logger::info(format!("收到 WM_POWERBROADCAST (0x{:X})，标记唤醒重建 DDC 句柄", wp));
                app.shared.ddc_reopen.store(REOPEN_POWER, SeqCst);
                app.shared.wake.set();
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_DPICHANGED => {
            // 窗口被拖到 DPI 不同的显示器：按新 DPI 更新缩放并重建客户区尺寸，避免画面被裁掉
            let new_dpi = (wp & 0xFFFF) as f32;
            if new_dpi > 0.0 {
                app.scale = new_dpi / 96.0;
            }
            let suggested = lp as *const RECT;
            let cw = (WIN_W * app.scale as f64).round() as i32;
            let ch = (WIN_H * app.scale as f64).round() as i32;
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: cw,
                bottom: ch,
            };
            AdjustWindowRectEx(&mut rc, WND_STYLE, 0, 0);
            let ow = rc.right - rc.left;
            let oh = rc.bottom - rc.top;
            let use_pos = !suggested.is_null();
            let (x, y) = if use_pos {
                ((*suggested).left, (*suggested).top)
            } else {
                (0, 0)
            };
            apply_client_size(hwnd, x, y, use_pos, ow, oh, cw, ch);
            app.refresh();
            app.invalidate();
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ if app.taskbar_created_msg != 0 && msg == app.taskbar_created_msg => {
            if app.tray_enabled {
                app.tray_add();
    // 注册全局快捷键 Ctrl+Alt+↑/↓：在独占全屏游戏中不切窗口、不抢焦点即可实时 ±5% 调光
    unsafe {
        let up_ok = RegisterHotKey(hwnd, HOTKEY_BRIGHT_UP, MOD_CONTROL | MOD_ALT, VK_UP) != 0;
        let down_ok = RegisterHotKey(hwnd, HOTKEY_BRIGHT_DOWN, MOD_CONTROL | MOD_ALT, VK_DOWN) != 0;
        if up_ok && down_ok {
            logger::info("全局快捷键已注册：Ctrl+Alt+↑ / Ctrl+Alt+↓ (±5%)");
        } else {
            logger::warn(format!(
                "全局快捷键部分或全部注册失败（可能被其他软件占用）：up={}, down={}",
                up_ok, down_ok
            ));
        }
    }
                if app.tray_ok {
                    logger::info("检测到任务栏重启，已重建托盘图标");
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// 把窗口外框调整到「客户区正好 cw×ch 像素」：最多试两次，按实际客户区差值补偿
/// （Win11 下 AdjustWindowRectEx 的边框/标题栏度量和真实窗口可能差几像素，不补偿会出现黑边或裁切）
#[allow(clippy::too_many_arguments)]
unsafe fn apply_client_size(
    hwnd: HWND,
    x: i32,
    y: i32,
    use_pos: bool,
    ow0: i32,
    oh0: i32,
    cw: i32,
    ch: i32,
) {
    let mut ow = ow0;
    let mut oh = oh0;
    for _ in 0..2 {
        if use_pos {
            SetWindowPos(hwnd, 0, x, y, ow, oh, SWP_NOZORDER | SWP_NOACTIVATE);
        } else {
            SetWindowPos(hwnd, 0, 0, 0, ow, oh, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE);
        }
        let mut cr = RECT::default();
        GetClientRect(hwnd, &mut cr);
        let dw = cw - (cr.right - cr.left);
        let dh = ch - (cr.bottom - cr.top);
        if dw == 0 && dh == 0 {
            break;
        }
        ow += dw;
        oh += dh;
    }
}

/// 逻辑客户区 420×676 在给定 DPI 下的物理像素客户区尺寸
fn client_size_for_dpi(dpi: u32) -> (i32, i32) {
    let scale = dpi as f64 / 96.0;
    (
        (WIN_W * scale).round() as i32,
        (WIN_H * scale).round() as i32,
    )
}

/// 窗口放在 (x,y) 时是否至少有一部分（80×60 像素）落在某块显示器内，避免恢复到“跑丢”的位置
fn window_pos_visible(x: i32, y: i32, ow: i32, oh: i32) -> bool {
    for d in ddc::enumerate_displays() {
        let (l, t, r, b) = d.rect;
        let ox = (x + ow).min(r) - x.max(l);
        let oy = (y + oh).min(b) - y.max(t);
        if ox >= 80 && oy >= 60 {
            return true;
        }
    }
    false
}

fn load_icon(inst: HINSTANCE, id: usize, size: i32, file: &std::path::Path) -> isize {
    unsafe {
        let h = LoadImageW(inst, id as *const u16, IMAGE_ICON, size, size, 0);
        if h != 0 {
            return h;
        }
        let p = wide_os(file.as_os_str());
        LoadImageW(0, p.as_ptr(), IMAGE_ICON, size, size, LR_LOADFROMFILE)
    }
}

// ------------------------- GUI 启动入口 -------------------------
/// 前台窗口切换（WinEventHook 回调，在本进程 UI 线程的消息循环里被调用）
static HOOK_SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

unsafe extern "system" fn foreground_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && id_object == OBJID_WINDOW && id_child == CHILDID_SELF {
        if let Some(sh) = HOOK_SHARED.get() {
            sh.wake.set(); // 立即唤醒监控线程重新判定，不用等下一次轮询
        }
    }
}

pub fn run(minimized: bool) {
    logger::init();

    // 单实例
    if std::env::var_os("AUTOBRIGHTNESS_NO_MUTEX").is_none() {
        let name = wide(r"Local\AutoBrightnessMonitor_Singleton");
        unsafe {
            SetLastError(0);
            let _hmutex = CreateMutexW(null_mut(), 0, name.as_ptr());
            if GetLastError() == ERROR_ALREADY_EXISTS {
                if minimized {
                    return;
                }
                let cls = wide("AutoBrightnessWidget");
                let existing = FindWindowW(cls.as_ptr(), null());
                if existing != 0 {
                    let mut pid: u32 = 0;
                    GetWindowThreadProcessId(existing, &mut pid);
                    if pid != 0 {
                        AllowSetForegroundWindow(pid);
                    }
                    PostMessageW(existing, WM_APP_SHOW, 0, 0);
                } else {
                    message_box(
                        0,
                        "花花自动亮度宝贝已经在运行啦～",
                        "花花自动亮度宝贝",
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                return;
            }
        }
    }

    let cfg = config::load_config();
    let monitor = match DisplayMonitor::new() {
        Ok(m) => m,
        Err(e) => {
            message_box(
                0,
                &format!("初始化显示器失败：\n{}", e),
                "花花自动亮度宝贝",
                MB_OK | MB_ICONERROR,
            );
            return;
        }
    };
    let initial = monitor.percent();
    let ddc_supported = monitor.supported;
    logger::info(format!(
        "启动：{}（{}）{}，初始亮度 {}%",
        monitor.label,
        monitor.device,
        fmt_names(&monitor.names),
        fmt_opt(initial)
    ));

    let steam = game::scan_steam_exes();
    let manual_games = game::load_manual_games();
    let exclude_list = game::load_exclude_list();
    let n_steam = steam.len();
    let n_manual = manual_games.len();
    let game_set = game::merge_game_lists(&steam, &manual_games, &exclude_list);

    let shared = Arc::new(Shared {
        ddc: Mutex::new(DdcState {
            monitor,
            initial,
        }),
        cfg: Mutex::new(cfg.clone()),
        stop: AtomicBool::new(false),
        wake: Signal::new(),
        in_game: AtomicBool::new(false),
        proc_name: Mutex::new(String::new()),
        why: Mutex::new(String::new()),
        current: Mutex::new(initial),
        names: Mutex::new((n_steam, n_manual)),
        supported: AtomicBool::new(ddc_supported),
        game_set: RwLock::new(game_set),
        exclude_set: RwLock::new(exclude_list),
        scan_running: AtomicBool::new(false),
        force_apply: AtomicBool::new(false),
        ddc_reopen: AtomicU8::new(REOPEN_NONE),
        manual_slot: Mutex::new(None),
        manual_gen: AtomicU64::new(0),
        manual_cv: Condvar::new(),
    });

    // 前台切换即时响应：WinEventHook 唤醒监控线程（轮询仍保留作兜底）
    let _ = HOOK_SHARED.set(shared.clone());
    let win_event_hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            0,
            Some(foreground_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if win_event_hook == 0 {
        logger::warn("前台切换监听注册失败，回退为轮询判定");
    }

    // GDI+
    let mut token: usize = 0;
    let input = GdiplusStartupInput {
        version: 1,
        debug_callback: null_mut(),
        suppress_background_thread: 0,
        suppress_external_codecs: 0,
    };
    unsafe {
        if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
            message_box(0, "GDI+ 初始化失败", "花花自动亮度宝贝", MB_OK | MB_ICONERROR);
            return;
        }
    }

    // DPI
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let dpi = unsafe { GetDpiForSystem() };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };

    let inst = unsafe { GetModuleHandleW(null()) };
    let icon_file = logger::base_dir().join("icon.ico");
    let (cx_icon, cx_small) = unsafe { (GetSystemMetrics(SM_CXICON).max(16), GetSystemMetrics(SM_CXSMICON).max(16)) };
    let hicon_big = load_icon(inst, 1, cx_icon, &icon_file);
    let hicon_small = load_icon(inst, 1, cx_small, &icon_file);
    let hicon_tray = load_icon(inst, 1, cx_small, &icon_file);
    let mut tray_icons = [hicon_tray, hicon_tray, hicon_tray];
    // 托盘状态图标：0 平时(默认) / 1 游戏(金色) / 2 暂停(灰色)；资源缺失时回退默认图标
    for (i, id) in [(1usize, 2usize), (2, 3)] {
        let h = load_icon(inst, id, cx_small, &icon_file);
        if h != 0 {
            tray_icons[i] = h;
        }
    }
    let hand_cursor = unsafe { LoadCursorW(0, 32649 as *const u16) }; // IDC_HAND
    let arrow_cursor = unsafe { LoadCursorW(0, 32512 as *const u16) }; // IDC_ARROW

    // 注册窗口类
    let class_name = wide("AutoBrightnessWidget");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: inst,
        hIcon: hicon_big,
        hCursor: arrow_cursor,
        hbrBackground: 0,
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: hicon_small,
    };
    if unsafe { RegisterClassExW(&wc) } == 0 {
        logger::warn("注册窗口类失败");
        return;
    }

    // 计算窗口尺寸与位置（客户区 420×676 逻辑单位）
    let cw = (WIN_W * scale as f64).round() as i32;
    let ch = (WIN_H * scale as f64).round() as i32;
    let style = WND_STYLE;
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: cw,
        bottom: ch,
    };
    unsafe {
        AdjustWindowRectEx(&mut rc, style, 0, 0);
    }
    let ow = rc.right - rc.left;
    let oh = rc.bottom - rc.top;
    let mut wa = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut wa as *mut RECT as *mut c_void,
            0,
        );
    }
    let mut x = wa.left + ((wa.right - wa.left) - ow) / 2;
    let mut y = wa.top + ((wa.bottom - wa.top) - oh) / 2;
    // 上次关闭时的位置还在屏幕上就回到原处，否则居中
    if let Some(wp) = cfg.window_pos {
        if window_pos_visible(wp.x, wp.y, ow, oh) {
            x = wp.x;
            y = wp.y;
        }
    }

    let mut app = Box::new(App::new(
        shared.clone(),
        scale,
        hand_cursor,
        arrow_cursor,
        tray_icons,
    ));
    let app_ptr: *mut App = &mut *app;
    let title = wide(&format!("花花自动亮度宝贝 v{}", env!("CARGO_PKG_VERSION")));
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            ow,
            oh,
            0,
            0,
            inst,
            app_ptr as *mut c_void,
        )
    };
    if hwnd == 0 {
        logger::warn(format!("创建窗口失败: {}", std::io::Error::last_os_error()));
        return;
    }
    app.hwnd = hwnd;
    // 窗口如果落在上次保存位置所在显示器，而那块屏的缩放与主屏不同（例如主屏 4K@150%、窗口在 1080p@100%），
    // 前面用的 GetDpiForSystem() 只是主屏缩放；建窗后按窗口实际所在显示器的 DPI 重算尺寸，否则窗口会偏大/偏小，
    // 要拖到另一块屏再拖回来触发 WM_DPICHANGED 才恢复正常。
    let actual_dpi = unsafe { GetDpiForWindow(hwnd) };
    let (ow, oh, cw, ch) = if actual_dpi > 0 && actual_dpi != dpi {
        app.scale = actual_dpi as f32 / 96.0;
        let (cw, ch) = client_size_for_dpi(actual_dpi);
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        unsafe {
            AdjustWindowRectEx(&mut rc, WND_STYLE, 0, 0);
        }
        (rc.right - rc.left, rc.bottom - rc.top, cw, ch)
    } else {
        (ow, oh, cw, ch)
    };
    // 建窗后按实际客户区再校正一次外框（Win11 边框度量与 AdjustWindowRectEx 可能有±几像素误差）
    unsafe {
        apply_client_size(hwnd, 0, 0, false, ow, oh, cw, ch);
    }
    app.tray_add();
    // 注册全局快捷键 Ctrl+Alt+↑/↓：在独占全屏游戏中不切窗口、不抢焦点即可实时 ±5% 调光
    unsafe {
        let up_ok = RegisterHotKey(hwnd, HOTKEY_BRIGHT_UP, MOD_CONTROL | MOD_ALT, VK_UP) != 0;
        let down_ok = RegisterHotKey(hwnd, HOTKEY_BRIGHT_DOWN, MOD_CONTROL | MOD_ALT, VK_DOWN) != 0;
        if up_ok && down_ok {
            logger::info("全局快捷键已注册：Ctrl+Alt+↑ / Ctrl+Alt+↓ (±5%)");
        } else {
            logger::warn(format!(
                "全局快捷键部分或全部注册失败（可能被其他软件占用）：up={}, down={}",
                up_ok, down_ok
            ));
        }
    }

    {
        let sh = shared.clone();
        thread::spawn(move || runtime::monitor_loop(sh));
    }
    {
        let sh = shared.clone();
        thread::spawn(move || runtime::manual_worker(sh));
    }

    unsafe {
        SetTimer(hwnd, 1, 400, null_mut());
    }
    app.refresh();
    if minimized {
        unsafe {
            if app.tray_ok {
                ShowWindow(hwnd, SW_HIDE);
            } else {
                ShowWindow(hwnd, SW_SHOWMINIMIZED);
            }
        }
    } else {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            SetForegroundWindow(hwnd);
        }
    }

    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if win_event_hook != 0 {
            UnhookWinEvent(win_event_hook);
        }
        GdiplusShutdown(token);
    }
    drop(app);
}

/// 根据当前已缓存的托盘状态解析重建/初始化托盘所需的图标索引与 tooltip
fn resolve_tray_state(tray_mode: u8, tray_tip: &str) -> (usize, &str) {
    let icon_idx = if tray_mode <= 2 { tray_mode as usize } else { 0 };
    let tip = if tray_tip.is_empty() {
        "花花自动亮度宝贝"
    } else {
        tray_tip
    };
    (icon_idx, tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wm_app_messages_are_distinct() {
        assert_ne!(WM_APP_SHOW, WM_APP_TRAY);
        assert!(WM_APP_TRAY >= 0x8000);
        assert!(WM_APP_SHOW >= 0x8000);
    }

    #[test]
    fn register_taskbar_created_message_succeeds() {
        let name = wide("TaskbarCreated");
        let msg1 = unsafe { RegisterWindowMessageW(name.as_ptr()) };
        let msg2 = unsafe { RegisterWindowMessageW(name.as_ptr()) };
        assert!(msg1 >= 0xC000 && msg1 <= 0xFFFF);
        assert_eq!(msg1, msg2);
    }

    #[test]
    fn resolve_tray_state_preserves_mode_and_tip() {
        assert_eq!(resolve_tray_state(255, ""), (0, "花花自动亮度宝贝"));
        assert_eq!(resolve_tray_state(0, "平时 · 14%"), (0, "平时 · 14%"));
        assert_eq!(resolve_tray_state(1, "游戏中 · 100%"), (1, "游戏中 · 100%"));
        assert_eq!(resolve_tray_state(2, "已暂停"), (2, "已暂停"));
        assert_eq!(resolve_tray_state(99, "fallback"), (0, "fallback"));
    }

    #[test]
    fn notify_icon_size_matches_win64() {
        assert_eq!(std::mem::size_of::<NOTIFYICONDATAW>(), 976);
    }

    #[test]
    fn slider_snap_and_hit() {
        let s = Slider::new(SliderKind::Fade, 444.0, 126.0, 330.0, 0.0, 5.0, 0.1, 1.0, 390.0);
        assert_eq!(s.value, 1.0);
        let mut s2 = Slider::new(SliderKind::Fade, 444.0, 126.0, 330.0, 0.0, 5.0, 0.1, 1.0, 390.0);
        s2.set_value(1.26);
        assert!((s2.value - 1.3).abs() < 1e-9);
        s2.set_value(4.6);
        assert!((s2.value - 4.6).abs() < 1e-9);
        s2.set_value(99.0);
        assert_eq!(s2.value, 5.0);
        assert!(s.hit(126.0, 444.0));
        assert!(s.hit(112.0, 460.0));
        assert!(!s.hit(100.0, 444.0));
    }

    #[test]
    fn slider_format() {
        let s = Slider::new(SliderKind::Idle, 372.0, 126.0, 330.0, 0.0, 100.0, 1.0, 14.0, 390.0);
        assert_eq!(s.fmt_val(), "14%");
        let f = Slider::new(SliderKind::Fade, 444.0, 126.0, 330.0, 0.0, 5.0, 0.1, 1.0, 390.0);
        assert_eq!(f.fmt_val(), "1.0s");
    }

    #[test]
    fn client_size_follows_window_dpi() {
        // 100% / 125% / 150% 下的物理客户区（420×676 逻辑单位）
        assert_eq!(client_size_for_dpi(96), (420, 676));
        assert_eq!(client_size_for_dpi(120), (525, 845));
        assert_eq!(client_size_for_dpi(144), (630, 1014));
    }

    #[test]
    fn stress_slider_extreme_coords_and_dpi() {
        let mut s = Slider::new(SliderKind::Manual, 268.0, 58.0, 330.0, 0.0, 100.0, 1.0, 50.0, 390.0);
        for x in (-5000..=5000).step_by(7) {
            s.set_x(x as f64);
            assert!((0.0..=100.0).contains(&s.value));
            let px = s.pos_x();
            assert!((58.0..=330.0).contains(&px));
        }
        // 极端左边界归零，验证负坐标 LPARAM 解码正确
        let neg_lp: LPARAM = ((-120i16 as u16) as isize) | (((268i16 as u16) as isize) << 16);
        let (lx, ly) = lparam_xy(neg_lp, 1.5);
        assert!(lx < 0.0);
        assert!((ly - 268.0 / 1.5).abs() < 1e-6);
        s.set_x(lx);
        assert_eq!(s.value, 0.0);

        for dpi in [96u32, 120, 144, 168, 192, 240, 288] {
            let (w, h) = client_size_for_dpi(dpi);
            assert!(w >= 420 && h >= 676);
        }
    }

    #[test]
    fn slider_edit_and_game_sync_rules() {
        // 平时状态下仅改 Idle 立即生效，改 Game/Fade 不串扰当前亮度
        assert!(should_apply_slider_edit(SliderKind::Idle, false));
        assert!(!should_apply_slider_edit(SliderKind::Game, false));
        assert!(!should_apply_slider_edit(SliderKind::Fade, false));

        // 游戏状态下仅改 Game 立即生效，改 Idle/Fade 不串扰游戏亮度
        assert!(!should_apply_slider_edit(SliderKind::Idle, true));
        assert!(should_apply_slider_edit(SliderKind::Game, true));
        assert!(!should_apply_slider_edit(SliderKind::Fade, true));

        // 自动切换开启且处于游戏中时，手动/滚轮/快捷键调光自动同步保存为默认游戏亮度
        assert!(should_sync_manual_to_game_cfg(true, true));
        assert!(!should_sync_manual_to_game_cfg(true, false));
        assert!(!should_sync_manual_to_game_cfg(false, true));
        assert!(!should_sync_manual_to_game_cfg(false, false));
    }
}