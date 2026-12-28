//! The count on this window's taskbar button (LLP 1271.008 D12).
use super::api::{app_window, windows, ClearAppBadgeArgs, Context, Operations, SetAppBadgeArgs};
use windows::{
    core::{Result as WinResult, HSTRING},
    Win32::{
        Foundation::HWND,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::{
            Shell::{ITaskbarList3, TaskbarList},
            WindowsAndMessaging::{CreateIcon, DestroyIcon, HICON},
        },
    },
};

#[derive(Default)]
pub struct Provider;

impl Operations for Provider {
    fn set_app_badge(&mut self, _: &Context, args: SetAppBadgeArgs) -> Result<bool, String> {
        let count = args.count as i32;
        if count < 0 || f64::from(count) != args.count {
            return Err("Give a whole count from 0 to 2147483647.".into());
        }
        show(count)
    }

    fn clear_app_badge(&mut self, _: &Context, _: ClearAppBadgeArgs) -> Result<bool, String> {
        show(0)
    }
}

fn show(count: i32) -> Result<bool, String> {
    let window = app_window().ok_or("The app has no window.")?;
    // The provider owns this thread. Release the taskbar before leaving COM.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let result = overlay(HWND(window), count);
        CoUninitialize();
        result.map(|()| true).map_err(|e| e.to_string())
    }
}

unsafe fn overlay(window: HWND, count: i32) -> WinResult<()> {
    let bar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
    bar.HrInit()?;
    if count == 0 {
        return bar.SetOverlayIcon(window, HICON::default(), &HSTRING::new());
    }
    let icon = badge(count)?;
    let result = bar.SetOverlayIcon(window, icon, &HSTRING::from(count.to_string()));
    // The taskbar keeps its own copy.
    DestroyIcon(icon)?;
    result
}

// One digit fits a 16-pixel overlay. For larger counts the description keeps the number.
unsafe fn badge(count: i32) -> WinResult<HICON> {
    let digit = [
        [0; 5],
        [2, 6, 2, 2, 7],
        [7, 1, 7, 4, 7],
        [7, 1, 7, 1, 7],
        [5, 5, 7, 1, 1],
        [7, 4, 7, 1, 7],
        [7, 4, 7, 5, 7],
        [7, 1, 2, 2, 2],
        [7, 5, 7, 5, 7],
        [7, 5, 7, 1, 7],
    ];
    let mut pixels = [0u32; 256];
    for y in 0..16i32 {
        for x in 0..16i32 {
            if (2 * x - 15).pow(2) + (2 * y - 15).pow(2) <= 256 {
                pixels[(y * 16 + x) as usize] = 0xffbe1c29;
            }
        }
    }
    if let Some(rows) = digit.get(count as usize) {
        for y in 0..10 {
            for x in 0..6 {
                if rows[y / 2] & (4 >> (x / 2)) != 0 {
                    pixels[(12 - y) * 16 + 5 + x] = u32::MAX;
                }
            }
        }
    }
    CreateIcon(
        None,
        16,
        16,
        1,
        32,
        [0; 32].as_ptr(),
        pixels.as_ptr().cast(),
    )
}
