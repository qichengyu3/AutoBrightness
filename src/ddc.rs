//! 显示器枚举与主显示器 DDC/CI 亮度控制（单屏版：只控制系统主显示器）
use std::ptr;
use std::time::Instant;

use crate::win::*;

#[derive(Clone, Debug)]
pub struct DisplayItem {
    pub hmon: isize,
    pub device: String,
    pub primary: bool,
    pub rect: (i32, i32, i32, i32),
    pub label: String,
}

unsafe extern "system" fn enum_cb(hmon: HMONITOR, _hdc: HDC, _rc: *mut RECT, lparam: LPARAM) -> i32 {
    let mut mi: MONITORINFOEXW = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut mi) != 0 {
        let list = &mut *(lparam as *mut Vec<DisplayItem>);
        let r = mi.rcMonitor;
        list.push(DisplayItem {
            hmon,
            device: from_wide(&mi.szDevice),
            primary: (mi.dwFlags & 1) != 0,
            rect: (r.left, r.top, r.right, r.bottom),
            label: String::new(),
        });
    }
    1
}

/// 枚举所有显示器：主屏排第一，其余按从左到右、从上到下排序（仅用于自检展示）
pub fn enumerate_displays() -> Vec<DisplayItem> {
    let mut list: Vec<DisplayItem> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            0,
            ptr::null(),
            Some(enum_cb),
            &mut list as *mut Vec<DisplayItem> as LPARAM,
        );
    }
    list.sort_by_key(|d| (if d.primary { 0 } else { 1 }, d.rect.0, d.rect.1));
    let mut sec = 0;
    for d in list.iter_mut() {
        if d.primary {
            d.label = "主屏".to_string();
        } else {
            sec += 1;
            d.label = format!("副屏{}", sec);
        }
    }
    list
}

/// 自动重建物理监视器句柄的最小间隔（秒），防止息屏或不支持 DDC 时高频重试
const REOPEN_THROTTLE_SECS: u64 = 15;

/// 主显示器的物理监视器封装（DDC/CI）
pub struct DisplayMonitor {
    pub arr: Vec<PHYSICAL_MONITOR>,
    pub count: usize,
    pub ranges: Vec<Option<(u32, u32)>>,
    pub names: Vec<String>,
    pub device: String,
    pub label: String,
    pub supported: bool,
    last_reopen_attempt: Option<Instant>,
}

impl DisplayMonitor {
    /// 打开系统主显示器并接管其物理监视器句柄
    pub fn new() -> Result<DisplayMonitor, String> {
        let mut m = DisplayMonitor {
            arr: Vec::new(),
            count: 0,
            ranges: Vec::new(),
            names: Vec::new(),
            device: String::new(),
            label: "主屏".to_string(),
            supported: false,
            last_reopen_attempt: None,
        };
        m.open()?;
        Ok(m)
    }

    /// 打开主显示器；成功后才销毁旧句柄，失败时保持原状态不变
    pub fn open(&mut self) -> Result<(), String> {
        let displays = enumerate_displays();
        if displays.is_empty() {
            return Err("找不到任何显示器".to_string());
        }
        let primary_idx = displays.iter().position(|d| d.primary).unwrap_or(0);
        let chosen = &displays[primary_idx];
        let chosen_hmon = chosen.hmon;
        let chosen_device = chosen.device.clone();
        let chosen_label = chosen.label.clone();

        let mut cnt: u32 = 0;
        unsafe {
            if GetNumberOfPhysicalMonitorsFromHMONITOR(chosen_hmon, &mut cnt) == 0 {
                return Err("获取显示器物理监视器数量失败".to_string());
            }
            if cnt == 0 {
                return Err(format!("{} 没有可用的物理监视器", chosen_label));
            }
            let mut arr: Vec<PHYSICAL_MONITOR> = (0..cnt).map(|_| PHYSICAL_MONITOR::default()).collect();
            if GetPhysicalMonitorsFromHMONITOR(chosen_hmon, cnt, arr.as_mut_ptr()) == 0 {
                return Err("GetPhysicalMonitorsFromHMONITOR 失败".to_string());
            }
            // 成功拿到新句柄后再销毁旧句柄
            if !self.arr.is_empty() {
                DestroyPhysicalMonitors(self.arr.len() as u32, self.arr.as_mut_ptr());
            }
            let names: Vec<String> = arr
                .iter()
                .map(|p| from_wide(&p.szPhysicalMonitorDescription))
                .collect();
            self.count = cnt as usize;
            self.ranges = vec![None; cnt as usize];
            self.names = names;
            self.arr = arr;
        }
        self.device = chosen_device;
        self.label = chosen_label;
        self.supported = self.percent().is_some();
        Ok(())
    }

    /// 当前亮度百分比（无法读取返回 None）
    pub fn percent(&self) -> Option<i32> {
        let (cur, mn, mx) = self.get()?;
        if mx <= mn {
            return None;
        }
        Some(crate::config::py_round((cur - mn) as f64 * 100.0 / (mx - mn) as f64) as i32)
    }

    /// 返回 (当前值, 最小值, 最大值)，失败返回 None
    pub fn get(&self) -> Option<(u32, u32, u32)> {
        for i in 0..self.count {
            let (mut mn, mut cur, mut mx) = (0u32, 0u32, 0u32);
            let ok = unsafe {
                GetMonitorBrightness(self.arr[i].hPhysicalMonitor, &mut mn, &mut cur, &mut mx)
            };
            if ok != 0 {
                return Some((cur, mn, mx));
            }
        }
        None
    }

    /// 返回当前系统主显示器的设备名（如 `\\.\DISPLAY1`），用于判断 WM_DISPLAYCHANGE 是否切换了主屏
    pub fn current_primary_device() -> Option<String> {
        let displays = enumerate_displays();
        displays
            .iter()
            .find(|d| d.primary)
            .or_else(|| displays.first())
            .map(|d| d.device.clone())
    }

    /// 探测当前句柄是否健康且仍指向当前系统主屏（避免独占全屏切分辨率时无谓销毁重建健康句柄）
    pub fn is_healthy_on_primary(&self) -> bool {
        if self.count == 0 || self.get().is_none() {
            return false;
        }
        match Self::current_primary_device() {
            Some(dev) => dev == self.device,
            None => false,
        }
    }

    /// 按需重建物理监视器句柄（息屏/休眠/热插拔后旧句柄可能失效）。
    /// `force == false` 时做 15 秒节流；返回是否重建成功。
    pub fn reopen_if_needed(&mut self, force: bool) -> bool {
        if !force {
            if let Some(t) = self.last_reopen_attempt {
                if t.elapsed() < std::time::Duration::from_secs(REOPEN_THROTTLE_SECS) {
                    return false;
                }
            }
        }
        if !force {
            self.last_reopen_attempt = Some(Instant::now());
        }
        match self.open() {
            Ok(()) => {
                self.last_reopen_attempt = Some(Instant::now());
                crate::logger::info(format!(
                    "DDC 句柄重建成功: {} {} (supported={})",
                    self.label, self.device, self.supported
                ));
                true
            }
            Err(e) => {
                // 强制重建失败（如休眠刚醒 I2C 未就绪）时不刷新节流时间，避免堵死后续重试
                crate::logger::warn(format!("DDC 句柄重建失败: {}", e));
                false
            }
        }
    }

    /// 底层写入亮度百分比（用缓存的量程，少一次 DDC 读取），全部成功返回 true
    fn set_raw(&mut self, percent: i32) -> bool {
        let percent = percent.clamp(0, 100) as u32;
        let mut ok_all = true;
        for i in 0..self.count {
            let rng = match self.ranges[i] {
                Some(r) => r,
                None => {
                    let (mut mn, mut cur, mut mx) = (0u32, 0u32, 0u32);
                    let ok = unsafe {
                        GetMonitorBrightness(self.arr[i].hPhysicalMonitor, &mut mn, &mut cur, &mut mx)
                    };
                    if ok != 0 {
                        let r = (mn, mx);
                        self.ranges[i] = Some(r);
                        r
                    } else {
                        ok_all = false;
                        continue;
                    }
                }
            };
            let (mn, mx) = rng;
            if mx <= mn {
                ok_all = false;
                self.ranges[i] = None;
                continue;
            }
            let val = mn + (mx - mn) * percent / 100;
            let ok = unsafe { SetMonitorBrightness(self.arr[i].hPhysicalMonitor, val) };
            if ok == 0 {
                ok_all = false;
                self.ranges[i] = None; // 下次重新读量程
            }
        }
        ok_all
    }

    /// 立即设置亮度百分比；若写入失败且无法读取当前亮度，自动节流重建句柄后重试一次
    pub fn set(&mut self, percent: i32) -> bool {
        if self.set_raw(percent) {
            return true;
        }
        if self.get().is_none() && self.reopen_if_needed(false) {
            return self.set_raw(percent);
        }
        false
    }

    /// 即时设置亮度（0 秒渐变，不做 250ms 回读阻塞校验），供托盘滚轮与全局快捷键快速调光使用
    pub fn set_immediate(&mut self, target: i32) -> bool {
        let target = target.clamp(0, 100);
        self.set(target)
    }

    /// 从当前亮度平滑渐变到 target：时间驱动 + smoothstep 缓入缓出；
    /// 无论是否走渐变，最后都会做一次写入回读校验
    pub fn transition(&mut self, target: i32, fade_seconds: f64) -> bool {
        self.transition_cancellable(target, fade_seconds, || false)
    }

    /// 可中断平滑渐变：每步检查 `is_cancelled()`，一旦被新请求或退出信号打断立即返回 false
    pub fn transition_cancellable<F>(&mut self, target: i32, fade_seconds: f64, is_cancelled: F) -> bool
    where
        F: Fn() -> bool,
    {
        if is_cancelled() {
            return false;
        }
        let target = target.clamp(0, 100);
        if self.get().is_none() {
            let _ = self.reopen_if_needed(false);
        }
        if is_cancelled() {
            return false;
        }
        if let Some((cur_val, mn, mx)) = self.get() {
            if fade_seconds > 0.0 && mx > mn {
                let start_pct = (cur_val - mn) as f64 * 100.0 / (mx - mn) as f64;
                let delta = target as f64 - start_pct;
                if delta.abs() >= 0.5 {
                    // 跨度小就缩短时长；30% 以上跨度用满 fade_seconds，3% 这种约 0.35 倍
                    let ratio = (delta.abs() / 30.0).clamp(0.35, 1.0);
                    let duration = fade_seconds * ratio;
                    let t0 = Instant::now();
                    let mut written: Option<i32> = None;
                    loop {
                        if is_cancelled() {
                            return false;
                        }
                        let el = t0.elapsed().as_secs_f64() / duration;
                        if el >= 1.0 {
                            break;
                        }
                        let eased = el * el * (3.0 - 2.0 * el);
                        let pct = crate::config::py_round(start_pct + delta * eased) as i32;
                        if Some(pct) != written {
                            self.set_raw(pct);
                            written = Some(pct);
                        }
                        std::thread::sleep(std::time::Duration::from_millis(12));
                    }
                }
            }
        }
        if is_cancelled() {
            return false;
        }
        if !self.set(target) {
            return false;
        }
        if is_cancelled() {
            return false;
        }
        self.verify_target(target)
    }

    /// 写入回读校验：部分显示器（DDC/CI 未开 / 休眠 / 转接器不透传）Set 返回成功但实际不生效，
    /// 读回确认目标值是否真正落地；读不到就按 API 结果算成功。
    fn verify_target(&mut self, target: i32) -> bool {
        if let Some(p) = self.percent() {
            if (p - target).abs() <= 2 {
                self.supported = true;
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
            if let Some(p2) = self.percent() {
                if (p2 - target).abs() <= 2 {
                    self.supported = true;
                    return true;
                }
                self.supported = false;
                return false;
            }
        }
        true
    }

    pub fn close(&mut self) {
        if !self.arr.is_empty() {
            unsafe {
                DestroyPhysicalMonitors(self.arr.len() as u32, self.arr.as_mut_ptr());
            }
            self.arr.clear();
        }
        self.count = 0;
        self.supported = false;
    }
}

impl Drop for DisplayMonitor {
    fn drop(&mut self) {
        self.close();
    }
}