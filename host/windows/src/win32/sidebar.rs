//! Native Win32 / Windows 11 Mica sidebar chrome for `aside toolbarPlacement="sidebar"`:
//! - Windows 11 DWM Mica backdrop (`DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_MAINWINDOW`)
//!   extended behind the sidebar pane via `DwmExtendFrameIntoClientArea`
//! - Native `IDC_SIZEWE` draggable split divider (clamped `160..=320` DIPs)
use super::*;
use std::cell::Cell;
use windows_sys::Win32::{
    Graphics::Dwm::{
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    },
    UI::Controls::MARGINS,
};

pub(crate) const DEFAULT_WIDTH: i32 = 220;
const MIN_WIDTH: i32 = 160;
const MAX_WIDTH: i32 = 320;
pub(crate) const TOP_INSET: f32 = 0.0;
const DIVIDER_SLOP: i32 = 4;

pub(super) struct Sidebar {
    width: Cell<i32>,
    dragging: Cell<bool>,
}

impl Sidebar {
    pub(super) unsafe fn new(hwnd: HWND) -> Result<Self, String> {
        // Request Windows 11 Mica backdrop when supported; harmless no-op on older builds.
        let backdrop: u32 = 2; // DWMSBT_MAINWINDOW
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&backdrop as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let sidebar = Self {
            width: Cell::new(DEFAULT_WIDTH),
            dragging: Cell::new(false),
        };
        sidebar.extend(hwnd);
        Ok(sidebar)
    }

    pub(super) unsafe fn destroy(&self) {}

    unsafe fn extend(&self, hwnd: HWND) {
        let dpi = GetDpiForWindow(hwnd).max(USER_DEFAULT_SCREEN_DPI);
        let margins = MARGINS {
            cxLeftWidth: scale_dip(self.width.get(), dpi),
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 0,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }

    pub(super) unsafe fn handle(
        &self,
        port: &Port,
        message: u32,
        _wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match message {
            WM_DPICHANGED | WM_ACTIVATE | WM_DWMCOMPOSITIONCHANGED => {
                self.extend(port.hwnd);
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
                    self.extend(port.hwnd);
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

    fn send_width(&self, port: &Port, width: u32) {
        let event = port.targets.capture(Input::SidebarWidth(width));
        if let Err(TrySendError::Full(_)) = port.tx.try_send(event) {
            unsafe { PostQuitMessage(2) };
        }
    }

    unsafe fn point_on_divider(&self, hwnd: HWND, x_px: i32) -> bool {
        let dpi = GetDpiForWindow(hwnd).max(USER_DEFAULT_SCREEN_DPI) as i32;
        let div_px = (self.width.get() * dpi + 48) / USER_DEFAULT_SCREEN_DPI as i32;
        (x_px - div_px).abs() <= DIVIDER_SLOP
    }

    unsafe fn cursor_on_divider(&self, hwnd: HWND) -> bool {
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
