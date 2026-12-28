//! The macOS close, minimize and zoom buttons (red, yellow, green) at the top left of every app
//! window, in the WhiteSur theme's colours and symbols (themes/WhiteSur-*/labwc, MIT, see CREDITS.md).
//!
//! Windows draws its own window buttons inside each app, so these are small see-through windows
//! laid over each app window, owned by it (so they stay on top of it, move, hide and minimize with
//! it, and never cover another window). A click sends the window the same command its own buttons
//! send. Skipped: dialogs, administrator windows (Windows does not let a normal app command them),
//! full-screen windows, and the dock and top bar. One copy runs per user.
use crate::{reg, sys};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// ------------------------------------------------------------------------- a tiny anti-aliased canvas

#[derive(Clone, Copy)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);   // 0..1, not premultiplied

fn hex(s: &str) -> Rgba {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    Rgba(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0)
}

pub struct Canvas { pub w: usize, pub h: usize, px: Vec<[f32; 4]> }   // premultiplied

impl Canvas {
    pub fn new(w: usize, h: usize, bg: Rgba) -> Canvas {
        Canvas { w, h, px: vec![[bg.0 * bg.3, bg.1 * bg.3, bg.2 * bg.3, bg.3]; w * h] }
    }
    /// Fills where `inside(x, y)` is true, 16 samples a pixel, within the box (x0, y0, x1, y1)
    fn fill(&mut self, c: Rgba, bx: (f32, f32, f32, f32), inside: impl Fn(f32, f32) -> bool) {
        let x0 = bx.0.floor().max(0.0) as usize;
        let y0 = bx.1.floor().max(0.0) as usize;
        let x1 = (bx.2.ceil() as usize).min(self.w);
        let y1 = (bx.3.ceil() as usize).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let mut n = 0;
                for sy in 0..4 { for sx in 0..4 {
                    if inside(x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0) { n += 1; }
                } }
                if n == 0 { continue; }
                let a = c.3 * n as f32 / 16.0;
                let p = &mut self.px[y * self.w + x];
                p[0] = c.0 * a + p[0] * (1.0 - a);
                p[1] = c.1 * a + p[1] * (1.0 - a);
                p[2] = c.2 * a + p[2] * (1.0 - a);
                p[3] = a + p[3] * (1.0 - a);
            }
        }
    }
    pub fn circle(&mut self, c: Rgba, cx: f32, cy: f32, r: f32) {
        self.fill(c, (cx - r, cy - r, cx + r, cy + r), |x, y| (x - cx).powi(2) + (y - cy).powi(2) <= r * r);
    }
    /// A line with round ends
    pub fn line(&mut self, c: Rgba, a: (f32, f32), b: (f32, f32), width: f32) {
        let r = width / 2.0;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let bx = (a.0.min(b.0) - r, a.1.min(b.1) - r, a.0.max(b.0) + r, a.1.max(b.1) + r);
        self.fill(c, bx, |x, y| {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / len2).clamp(0.0, 1.0);
            let (px, py) = (a.0 + t * dx, a.1 + t * dy);
            (x - px).powi(2) + (y - py).powi(2) <= r * r
        });
    }
    pub fn polygon(&mut self, c: Rgba, pts: &[(f32, f32)]) {
        let bx = pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
        self.fill(c, bx, |x, y| {
            let mut inside = false;
            let mut j = pts.len() - 1;
            for i in 0..pts.len() {
                let (pi, pj) = (pts[i], pts[j]);
                if (pi.1 > y) != (pj.1 > y) && x < (pj.0 - pi.0) * (y - pi.1) / (pj.1 - pi.1) + pi.0 { inside = !inside; }
                j = i;
            }
            inside
        });
    }
    /// Premultiplied BGRA bytes, top row first
    pub fn bgra(&self) -> Vec<u8> {
        self.px.iter().flat_map(|p| {
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            [q(p[2]), q(p[1]), q(p[0]), q(p[3])]
        }).collect()
    }
    #[cfg(test)]
    pub fn alpha_at(&self, x: usize, y: usize) -> f32 { self.px[y * self.w + x][3] }
}

// ------------------------------------------------------------------------------- the three buttons

const GWL_STYLE_: WINDOW_LONG_PTR_INDEX = GWL_STYLE;
const GWL_EXSTYLE_: WINDOW_LONG_PTR_INDEX = GWL_EXSTYLE;
const WS_CHILD_: u32 = 0x4000_0000;
const WS_SYSMENU_: u32 = 0x0008_0000;
const WS_MINIMIZEBOX_: u32 = 0x0002_0000;
const WS_MAXIMIZEBOX_: u32 = 0x0001_0000;
const WS_EX_TOOLWINDOW_: u32 = 0x80;
const WS_EX_NOACTIVATE_: u32 = 0x0800_0000;

fn style(h: HWND, i: WINDOW_LONG_PTR_INDEX) -> u32 { unsafe { GetWindowLongPtrW(h, i) as u32 } }

fn class_of(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// The window as it is drawn (without the invisible resize borders)
fn frame(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { let _ = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, std::mem::size_of::<RECT>() as u32); }
    r
}

fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as _, 4).is_ok() && v != 0 }
}

struct Lights {
    target: HWND,
    hwnd: HWND,
    chromium: bool,
    s: f32,
    hover: bool, tracking: bool, active: bool, zoomed: bool, can_min: bool, can_max: bool, light: bool,
    pressed: i32,
    shown: bool,
    last: (i32, i32, i32, i32),
    drawn: String,
}

const FILL: [&str; 3] = ["#e9524a", "#f1ae1b", "#59c837"];   // WhiteSur (labwc/*.svg): close, minimize, zoom

impl Lights {
    fn new(target: HWND) -> Option<Lights> {
        let chromium = class_of(target) == "Chrome_WidgetWin_1";
        let ex = WINDOW_EX_STYLE(0x80000 | WS_EX_TOOLWINDOW_ | WS_EX_NOACTIVATE_);   // layered, tool window, no focus
        let make = |owner: Option<HWND>| unsafe {
            CreateWindowExW(ex, w!("macstyle-buttons"), w!("macstyle window buttons"), WS_POPUP, 0, 0, 1, 1, owner, None, GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0)), None).ok()
        };
        // Owned by the app window where Windows allows it (not for Store apps' frames), so it also
        // minimizes and hides with it; update() keeps it just above its window either way
        let hwnd = make(Some(target)).or_else(|| make(None))?;
        Some(Lights { target, hwnd, chromium, s: 1.0, hover: false, tracking: false, active: false, zoomed: false, can_min: false, can_max: false, light: false, pressed: -1, shown: false, last: (i32::MIN, 0, 0, 0), drawn: String::new() })
    }

    fn u(&self, v: f32) -> i32 { (v * self.s).round() as i32 }
    fn cell(&self, x: i32) -> i32 {
        let i = (x - self.u(2.0)) / self.u(20.0).max(1);
        if x < self.u(2.0) || i > 2 { -1 } else { i }
    }

    /// Place over the window's top left corner and redraw when anything changed
    fn update(&mut self, active: bool, light: bool) {
        unsafe {
            if !IsWindow(Some(self.target)).as_bool() { return; }
            let dpi = GetDpiForWindow(self.target);
            self.s = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let st = style(self.target, GWL_STYLE_);
            self.can_min = st & WS_MINIMIZEBOX_ != 0;
            self.can_max = st & WS_MAXIMIZEBOX_ != 0;
            self.zoomed = IsZoomed(self.target).as_bool();
            self.active = active;
            self.light = light;
            let f = frame(self.target);
            let (w, h) = (self.u(64.0), self.u(24.0));
            // Centred on the row of the app's own window buttons, where Windows reports it;
            // Chromium browsers and apps on their tab row
            let mut cy = self.u(if self.chromium { 20.0 } else { 16.0 });
            let mut cb = RECT::default();
            let mut wr = RECT::default();
            if !self.chromium && DwmGetWindowAttribute(self.target, DWMWA_CAPTION_BUTTON_BOUNDS, &mut cb as *mut _ as _, std::mem::size_of::<RECT>() as u32).is_ok()
                && GetWindowRect(self.target, &mut wr).is_ok() {
                let mid = wr.top + (cb.top + cb.bottom) / 2 - f.top;
                if cb.bottom > cb.top && mid >= self.u(10.0) && mid <= self.u(32.0) { cy = mid; }
            }
            let (x, y) = (f.left + self.u(4.0), f.top + cy - h / 2);
            let key = format!("{}{}{}{}{}{}{}{}{}", self.s, self.hover, self.active, self.zoomed, self.can_min, self.can_max, self.light, self.pressed, w);
            if key != self.drawn || w != self.last.2 || h != self.last.3 { self.draw(x, y, w, h); self.drawn = key; }
            else if x != self.last.0 || y != self.last.1 {
                let _ = SetWindowPos(self.hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
            // Directly above its window: being owned by a window of another app does not keep it
            // there when that app brings its window to the front, so it is put back each time
            let prev = GetWindow(self.target, GW_HWNDPREV).unwrap_or_default();
            if prev != self.hwnd {
                let _ = SetWindowPos(self.hwnd, Some(prev), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
            if !self.shown {
                let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                self.shown = true;
            }
            self.last = (x, y, w, h);
        }
    }

    fn picture(&self, w: i32, h: i32) -> Canvas {
        let mut c = Canvas::new(w as usize, h as usize, Rgba(0.0, 0.0, 0.0, 1.0 / 255.0));   // all but invisible, so the whole strip takes the clicks
        let d = 12.0 * self.s;
        let u = d / 14.0;
        let cy = h as f32 / 2.0;
        let grey = if self.light { hex("#cecece") } else { hex("#5d5d5d") };
        let symbol = Rgba(0.0, 0.0, 0.0, 128.0 / 255.0);
        for (i, fill) in FILL.iter().enumerate() {
            let enabled = i == 0 || (i == 1 && self.can_min) || (i == 2 && self.can_max);
            let cx = self.u(2.0) as f32 + self.u(20.0) as f32 * i as f32 + self.u(20.0) as f32 / 2.0;
            let mut col = if (self.active || self.hover) && enabled { hex(fill) } else { grey };
            if self.pressed == i as i32 && enabled { col = Rgba(col.0 * 0.82, col.1 * 0.82, col.2 * 0.82, col.3); }
            c.circle(col, cx, cy, d / 2.0);
            if !(self.hover && enabled) { continue; }
            let p = |x: f32, y: f32| (cx + x * u, cy + y * u);
            let pen = 1.9 * u;
            match i {
                0 => { c.line(symbol, p(-2.1, -2.1), p(2.1, 2.1), pen); c.line(symbol, p(-2.1, 2.1), p(2.1, -2.1), pen); }
                1 => c.line(symbol, p(-3.0, 0.0), p(3.0, 0.0), pen),
                _ if !self.zoomed => {   // two arrows pointing out (WhiteSur max_hover)
                    c.polygon(symbol, &[p(-1.6, -3.0), p(3.0, 1.6), p(3.0, -2.0), p(2.0, -3.0)]);
                    c.polygon(symbol, &[p(-3.0, -1.6), p(-3.0, 2.0), p(-2.0, 3.0), p(1.6, 3.0)]);
                }
                _ => {   // two arrows pointing in (WhiteSur max_toggled_hover)
                    c.polygon(symbol, &[p(4.2, 0.0), p(0.8, 0.0), p(0.0, -0.8), p(0.0, -4.2)]);
                    c.polygon(symbol, &[p(-4.2, 0.0), p(-0.8, 0.0), p(0.0, 0.8), p(0.0, 4.2)]);
                }
            }
        }
        c
    }

    fn draw(&self, x: i32, y: i32, w: i32, h: i32) {
        let pixels = self.picture(w, h).bgra();
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32,
                biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            if let Ok(bmp) = CreateDIBSection(Some(mem), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
                let old = SelectObject(mem, bmp.into());
                let pos = POINT { x, y };
                let size = SIZE { cx: w, cy: h };
                let src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
                let _ = UpdateLayeredWindow(self.hwnd, Some(screen), Some(&pos), Some(&size), Some(mem), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
            }
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
        }
    }

    fn redraw(&mut self) { self.drawn.clear(); let (a, l) = (self.active, self.light); self.update(a, l); }

    fn press(&self, i: i32) {
        let cmd = match i {
            0 => SC_CLOSE,
            1 if self.can_min => SC_MINIMIZE,
            2 if self.can_max => if unsafe { IsZoomed(self.target).as_bool() } { SC_RESTORE } else { SC_MAXIMIZE },
            _ => return,
        };
        unsafe { let _ = PostMessageW(Some(self.target), WM_SYSCOMMAND, WPARAM(cmd as usize), LPARAM(0)); }
    }

    fn close(&self) { unsafe { let _ = DestroyWindow(self.hwnd); } }
}

// ------------------------------------------------------------------------------------- the manager

const SKIP_CLASS: &[&str] = &["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW", "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow", "TopLevelWindowForOverflowXamlIsland", "NotifyIconOverflowWindow",
    "ForegroundStaging", "MultitaskingViewFrame", "TaskListThumbnailWnd", "#32768", "#32770",
    "Xaml_WindowedPopupClass", "ConsoleWindowClass_Hidden", "SysShadow", "tooltips_class32", "macstyle-buttons"];
const SKIP_PROCESS: &[&str] = &["seelen-ui", "slu-service", "ShellExperienceHost", "StartMenuExperienceHost", "SearchHost",
    "SearchApp", "TextInputHost", "LockApp", "ShellHost", "PowerToys.PowerLauncher", "QuickLook"];

#[derive(Default)]
struct Manager {
    lights: HashMap<isize, Lights>,
    by_win: HashMap<isize, isize>,
    skip_pid: HashMap<u32, bool>,
    light: bool,
    me: u32,
    me_elevated: bool,
}

thread_local! {
    static M: RefCell<Manager> = RefCell::new(Manager::default());
    static MAIN_THREAD: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

const WM_SYNC: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;

impl Manager {
    // Shell parts, and apps running as administrator (Windows blocks commands to them from a
    // normal app, so their own buttons are the ones that work)
    fn skip(&mut self, pid: u32) -> bool {
        if let Some(&r) = self.skip_pid.get(&pid) { return r; }
        let r = match sys::process_path(pid) {
            None => true,
            Some(p) => {
                let stem = std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                SKIP_PROCESS.iter().any(|s| s.eq_ignore_ascii_case(&stem))
                    || match sys::process_elevated(pid) { None => true, Some(e) => e && !self.me_elevated }
            }
        };
        if self.skip_pid.len() > 2000 { self.skip_pid.clear(); }
        self.skip_pid.insert(pid, r);
        r
    }

    fn eligible(&mut self, h: HWND) -> bool {
        unsafe {
            if !IsWindow(Some(h)).as_bool() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked(h) { return false; }
            let (st, ex) = (style(h, GWL_STYLE_), style(h, GWL_EXSTYLE_));
            if st & WS_CHILD_ != 0 || ex & WS_EX_TOOLWINDOW_ != 0 || ex & WS_EX_NOACTIVATE_ != 0 { return false; }
            // An app window: a system menu and a minimize or maximize button (not a dialog)
            if st & WS_SYSMENU_ == 0 || st & (WS_MINIMIZEBOX_ | WS_MAXIMIZEBOX_) == 0 { return false; }
            let class = class_of(h);
            if SKIP_CLASS.iter().any(|c| c.eq_ignore_ascii_case(&class)) { return false; }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == self.me || self.skip(pid) { return false; }
            let f = frame(h);
            if f.right - f.left < 200 || f.bottom - f.top < 80 { return false; }
            // Full screen (a video, a game, F11 in a browser): no buttons, like macOS
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            !(GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool()
                && f.left <= mi.rcMonitor.left && f.top <= mi.rcMonitor.top && f.right >= mi.rcMonitor.right && f.bottom >= mi.rcMonitor.bottom)
        }
    }

    fn sync(&mut self) {
        self.light = reg::get_dword(r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(1);
        let mut found: Vec<HWND> = Vec::new();
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
            unsafe { (*(l.0 as *mut Vec<HWND>)).push(h); }
            TRUE
        }
        unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)); }
        let fg = unsafe { GetForegroundWindow() };
        let mut keep = HashSet::new();
        for h in found {
            if !self.eligible(h) { continue; }
            keep.insert(h.0 as isize);
            let light = self.light;
            if !self.lights.contains_key(&(h.0 as isize)) {
                let Some(l) = Lights::new(h) else { continue };
                self.by_win.insert(l.hwnd.0 as isize, h.0 as isize);
                self.lights.insert(h.0 as isize, l);
            }
            if let Some(l) = self.lights.get_mut(&(h.0 as isize)) { l.update(fg == h, light); }
        }
        let gone: Vec<isize> = self.lights.keys().filter(|k| !keep.contains(k)).cloned().collect();
        for k in gone {
            if let Some(l) = self.lights.remove(&k) { self.by_win.remove(&(l.hwnd.0 as isize)); l.close(); }
        }
    }

    fn restack(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        let light = self.light;
        for l in self.lights.values_mut() { l.update(fg == l.target, light); }
    }

    fn on_event(&mut self, ev: u32, h: HWND, obj: i32, child: i32) {
        if ev == EVENT_OBJECT_REORDER { self.restack(); return; }   // windows changed order
        if obj != 0 || child != 0 { return; }   // the window itself, not a part of it
        if ev == EVENT_OBJECT_LOCATIONCHANGE {
            if self.lights.contains_key(&(h.0 as isize)) {
                if self.eligible(h) {
                    let fg = unsafe { GetForegroundWindow() };
                    let light = self.light;
                    if let Some(l) = self.lights.get_mut(&(h.0 as isize)) { l.update(fg == h, light); }
                } else { self.sync(); }
            }
            return;
        }
        self.sync();
    }
}

fn later() { unsafe { let _ = PostThreadMessageW(MAIN_THREAD.with(|t| t.get()), WM_SYNC, WPARAM(0), LPARAM(0)); } }

unsafe extern "system" fn on_win_event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    M.with(|m| match m.try_borrow_mut() { Ok(mut m) => m.on_event(ev, h, obj, child), Err(_) => later() });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),   // a click leaves the app in front as it is
        WM_NCHITTEST => return LRESULT(1),                            // all of it is clickable
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let x = (lp.0 & 0xFFFF) as i16 as i32;
            M.with(|m| {
                let Ok(mut m) = m.try_borrow_mut() else { return };
                let Some(&t) = m.by_win.get(&(hwnd.0 as isize)) else { return };
                let Some(l) = m.lights.get_mut(&t) else { return };
                match msg {
                    WM_MOUSEMOVE => {
                        if !l.tracking {
                            let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                            unsafe { let _ = TrackMouseEvent(&mut tme); }
                            l.tracking = true;
                        }
                        if !l.hover { l.hover = true; l.redraw(); }
                    }
                    WM_MOUSELEAVE => { l.tracking = false; l.hover = false; l.pressed = -1; l.redraw(); }
                    WM_LBUTTONDOWN => { l.pressed = l.cell(x); l.redraw(); }
                    _ => {
                        let (i, was) = (l.cell(x), l.pressed);
                        l.pressed = -1;
                        l.redraw();
                        if i >= 0 && i == was { l.press(i); }
                    }
                }
            });
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub fn run() -> i32 {
    unsafe {
        let name = sys::wide(r"Local\macstyle-window-buttons");
        let _mutex = CreateMutexW(None, true, PCWSTR(name.as_ptr()));
        if GetLastError() == ERROR_ALREADY_EXISTS { return 0; }   // already running
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_err() { let _ = SetProcessDPIAware(); }
        MAIN_THREAD.with(|t| t.set(GetCurrentThreadId()));
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: GetModuleHandleW(None).map(|m| HINSTANCE(m.0)).unwrap_or_default(),
            lpszClassName: w!("macstyle-buttons"), ..Default::default() };
        RegisterClassW(&wc);
        M.with(|m| {
            let mut m = m.borrow_mut();
            m.me = std::process::id();
            m.me_elevated = sys::self_elevated();
        });
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE), (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)] {
            SetWinEventHook(a, b, None, Some(on_win_event), 0, 0, flags);
        }
        SetTimer(None, 0, 500, None);   // a full check twice a second, for anything the events miss
        M.with(|m| m.borrow_mut().sync());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.hwnd.is_invalid() && (msg.message == WM_TIMER || msg.message == WM_SYNC) {
                M.with(|m| if let Ok(mut m) = m.try_borrow_mut() { m.sync() });
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canvas_draws_a_round_button() {
        let mut c = Canvas::new(24, 24, Rgba(0.0, 0.0, 0.0, 1.0 / 255.0));
        c.circle(hex("#e9524a"), 12.0, 12.0, 6.0);
        assert!(c.alpha_at(12, 12) > 0.99);
        assert!(c.alpha_at(0, 0) < 0.01);
        let edge = c.alpha_at(16, 16);   // the rim, on the diagonal: partly covered
        assert!(edge > 0.05 && edge < 1.0, "{edge}");
        let b = c.bgra();
        assert_eq!(&b[(12 * 24 + 12) * 4..(12 * 24 + 12) * 4 + 4], &[0x4a, 0x52, 0xe9, 255]);
    }
}
