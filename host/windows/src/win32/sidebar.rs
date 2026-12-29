//! Native Win32 / Windows 11 sidebar chrome for `aside toolbarPlacement="sidebar"`:
//! - Real native Win32 child `BUTTON` (`BS_OWNERDRAW`) toggle control at top-left
//! - Native `IDC_SIZEWE` draggable split divider (clamped `160..=320` DIPs)
//! - `F9` and `Ctrl+Shift+S` keyboard toggle
//! - Windows 11 DWM Mica backdrop hint (`DWMWA_SYSTEMBACKDROP_TYPE`)
use super::*;
use std::cell::Cell;
use windows_sys::Win32::{
    Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE},
    UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
};

pub(crate) const DEFAULT_WIDTH: i32 = 220;
const MIN_WIDTH: i32 = 160;
const MAX_WIDTH: i32 = 320;
pub(crate) const TOP_INSET: f32 = 44.0;
const TOGGLE_ID: usize = 0x7001;
const DIVIDER_SLOP: i32 = 4;

pub(super) struct Sidebar {
    button: HWND,
    visible: Cell<bool>,
    width: Cell<i32>,
    last_width: Cell<i32>,
    dragging: Cell<bool>,
    dark: Cell<bool>,
}

impl Sidebar {
    pub(super) unsafe fn new(hwnd: HWND, dark: bool) -> Result<Self, String> {
        // Request Windows 11 Mica backdrop when supported; harmless no-op on older builds.
        let backdrop: u32 = 2; // DWMSBT_MAINWINDOW
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&backdrop as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let dpi = GetDpiForWindow(hwnd).max(USER_DEFAULT_SCREEN_DPI);
        let (x, y, w, h) = button_rect(dpi);
        let button = CreateWindowExW(
            0,
            w!("BUTTON"),
            w!("Toggle Sidebar"),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
            x,
            y,
            w,
            h,
            hwnd,
            TOGGLE_ID as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if button.is_null() {
            return Err(error("CreateWindowExW(SidebarButton)"));
        }
        Ok(Self {
            button,
            visible: Cell::new(true),
            width: Cell::new(DEFAULT_WIDTH),
            last_width: Cell::new(DEFAULT_WIDTH),
            dragging: Cell::new(false),
            dark: Cell::new(dark),
        })
    }

    pub(super) unsafe fn destroy(&self) {
        if !self.button.is_null() && IsWindow(self.button) != 0 {
            DestroyWindow(self.button);
        }
    }

    pub(super) unsafe fn handle(
        &self,
        port: &Port,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        #[cfg(feature = "system-theme")]
        {
            let dark = port.targets.dark.load(std::sync::atomic::Ordering::Acquire);
            if self.dark.replace(dark) != dark && !self.button.is_null() {
                InvalidateRect(self.button, null(), 0);
            }
        }
        match message {
            WM_DPICHANGED => {
                let dpi = GetDpiForWindow(port.hwnd).max(USER_DEFAULT_SCREEN_DPI);
                let (x, y, w, h) = button_rect(dpi);
                MoveWindow(self.button, x, y, w, h, 1);
                None
            }
            WM_COMMAND
                if (wparam & 0xffff) == TOGGLE_ID
                    && ((wparam >> 16) & 0xffff) == BN_CLICKED as usize =>
            {
                self.toggle(port);
                SetFocus(port.hwnd);
                Some(0)
            }
            WM_DRAWITEM if wparam == TOGGLE_ID => {
                let dis = lparam as *const DRAWITEMSTRUCT;
                if !dis.is_null() {
                    draw_toggle_button(&*dis, self.dark.get(), self.visible.get());
                }
                Some(1)
            }
            WM_KEYDOWN => {
                let held = modifiers();
                let repeat = lparam & (1 << 30) != 0;
                let key = wparam as u16;
                let f9 = key == VK_F9 && held == Held::default();
                let chord =
                    key == b'S' as u16 && held.control && held.shift && !held.alt && !held.meta;
                if !repeat && (f9 || chord) {
                    self.toggle(port);
                    return Some(0);
                }
                None
            }
            WM_SETCURSOR if (lparam & 0xffff) as u32 == HTCLIENT => {
                if self.dragging.get() || self.cursor_on_divider(port.hwnd) {
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                    return Some(1);
                }
                None
            }
            WM_LBUTTONDOWN => {
                let x = lparam as i16 as i32;
                if self.point_on_divider(port.hwnd, x) {
                    self.dragging.set(true);
                    SetCapture(port.hwnd);
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                    return Some(0);
                }
                None
            }
            WM_MOUSEMOVE if self.dragging.get() => {
                let x = lparam as i16 as i32;
                let dpi = GetDpiForWindow(port.hwnd).max(USER_DEFAULT_SCREEN_DPI) as i32;
                let dip = ((x * USER_DEFAULT_SCREEN_DPI as i32) + dpi / 2) / dpi;
                let clamped = dip.clamp(MIN_WIDTH, MAX_WIDTH);
                if clamped != self.width.get() {
                    self.width.set(clamped);
                    self.last_width.set(clamped);
                    self.send_width(port, clamped as u32);
                }
                Some(0)
            }
            WM_LBUTTONUP if self.dragging.get() => {
                self.dragging.set(false);
                if GetCapture() == port.hwnd {
                    ReleaseCapture();
                }
                Some(0)
            }
            WM_CAPTURECHANGED | WM_CANCELMODE if self.dragging.get() => {
                self.dragging.set(false);
                None
            }
            _ => None,
        }
    }

    unsafe fn toggle(&self, port: &Port) {
        let next = !self.visible.get();
        self.visible.set(next);
        let width = if next {
            let restored = self.last_width.get().clamp(MIN_WIDTH, MAX_WIDTH);
            self.width.set(restored);
            restored as u32
        } else {
            let cur = self.width.get();
            if (MIN_WIDTH..=MAX_WIDTH).contains(&cur) {
                self.last_width.set(cur);
            }
            self.width.set(0);
            0
        };
        self.send_width(port, width);
        InvalidateRect(self.button, null(), 0);
    }

    fn send_width(&self, port: &Port, width: u32) {
        let event = port.targets.capture(Input::SidebarWidth(width));
        if let Err(TrySendError::Full(_)) = port.tx.try_send(event) {
            unsafe { PostQuitMessage(2) };
        }
    }

    unsafe fn point_on_divider(&self, hwnd: HWND, x_px: i32) -> bool {
        if !self.visible.get() {
            return false;
        }
        let dpi = GetDpiForWindow(hwnd).max(USER_DEFAULT_SCREEN_DPI) as i32;
        let div_px = (self.width.get() * dpi + 48) / USER_DEFAULT_SCREEN_DPI as i32;
        (x_px - div_px).abs() <= DIVIDER_SLOP
    }

    unsafe fn cursor_on_divider(&self, hwnd: HWND) -> bool {
        if !self.visible.get() {
            return false;
        }
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) == 0 || ScreenToClient(hwnd, &mut pt) == 0 {
            return false;
        }
        self.point_on_divider(hwnd, pt.x)
    }
}

fn scale_dip(dip: i32, dpi: u32) -> i32 {
    (dip * dpi as i32 + 48) / USER_DEFAULT_SCREEN_DPI as i32
}

fn button_rect(dpi: u32) -> (i32, i32, i32, i32) {
    (
        scale_dip(8, dpi),
        scale_dip(8, dpi),
        scale_dip(32, dpi),
        scale_dip(28, dpi),
    )
}

unsafe fn draw_toggle_button(dis: &DRAWITEMSTRUCT, dark: bool, open: bool) {
    let dc = dis.hDC;
    let r = dis.rcItem;
    let pressed = (dis.itemState & ODS_SELECTED) != 0;
    let focused = (dis.itemState & ODS_FOCUS) != 0;

    // Colorref is 0x00BBGGRR.
    let outer_bg = if dark { 0x0024_2020 } else { 0x00f3_f3f3 };
    let fill = match (dark, pressed, open) {
        (true, true, _) => 0x003e_3e44,
        (true, false, true) => 0x0030_3036,
        (true, false, false) => 0x0028_282e,
        (false, true, _) => 0x00d8_d8de,
        (false, false, true) => 0x00e6_e6ec,
        (false, false, false) => 0x00ee_eef2,
    };
    let border = if focused {
        if dark {
            0x00ff_b860
        } else {
            0x00c0_6700
        }
    } else if dark {
        0x004a_4a52
    } else {
        0x00ce_ced6
    };
    let ink = if dark { 0x00f0_f0f4 } else { 0x0020_2024 };

    let bg_brush = CreateSolidBrush(outer_bg);
    FillRect(dc, &r, bg_brush);
    DeleteObject(bg_brush as _);

    let pen = CreatePen(PS_SOLID, 1, border);
    let brush = CreateSolidBrush(fill);
    let old_pen = SelectObject(dc, pen as _);
    let old_brush = SelectObject(dc, brush as _);
    let radius = ((r.bottom - r.top) / 4).max(4);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    DeleteObject(pen as _);
    DeleteObject(brush as _);

    // Draw crisp Fluent sidebar-panel glyph centered inside button.
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let gw = (w * 5 / 10).max(12);
    let gh = (h * 5 / 10).max(10);
    let gx = r.left + (w - gw) / 2;
    let gy = r.top + (h - gh) / 2;
    let split_x = gx + (gw / 3).max(4);

    let icon_pen = CreatePen(PS_SOLID, 1, ink);
    let null_brush = GetStockObject(HOLLOW_BRUSH);
    let prev_pen = SelectObject(dc, icon_pen as _);
    let prev_brush = SelectObject(dc, null_brush);
    RoundRect(dc, gx, gy, gx + gw, gy + gh, 3, 3);
    MoveToEx(dc, split_x, gy + 1, null_mut());
    LineTo(dc, split_x, gy + gh - 1);
    if open {
        let bar_rect = RECT {
            left: gx + 2,
            top: gy + 2,
            right: split_x - 1,
            bottom: gy + gh - 2,
        };
        let fill_brush = CreateSolidBrush(ink);
        FillRect(dc, &bar_rect, fill_brush);
        DeleteObject(fill_brush as _);
    }
    SelectObject(dc, prev_pen);
    SelectObject(dc, prev_brush);
    DeleteObject(icon_pen as _);
}
