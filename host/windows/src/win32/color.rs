//! The Windows colour chooser for a painted colour input (LLP 1271.002 D5).

use windows_sys::Win32::{
    Foundation::HWND,
    UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW},
};

fn rgb(value: &str) -> u32 {
    let Some(value) = value.strip_prefix('#').filter(|value| value.len() == 6) else {
        return 0;
    };
    u32::from_str_radix(value, 16).map_or(0, |value| {
        // ChooseColor uses COLORREF's BGR byte order.
        (value & 0x0000_ff00) | ((value & 0x0000_00ff) << 16) | ((value & 0x00ff_0000) >> 16)
    })
}

fn hex(value: u32) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        value & 0xff,
        (value >> 8) & 0xff,
        (value >> 16) & 0xff
    )
}

pub(super) fn choose(owner: HWND, value: &str) -> Option<String> {
    let mut custom = [0u32; 16];
    let mut dialog = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: rgb(value),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    (unsafe { ChooseColorW(&mut dialog) } != 0).then(|| hex(dialog.rgbResult))
}

#[cfg(test)]
mod tests {
    use super::{hex, rgb};

    #[test]
    fn seeded_color_wire_round_trips_through_colorref() {
        for value in ["#000000", "#123456", "#abcdef"] {
            assert_eq!(hex(rgb(value)), value);
        }
    }

    #[test]
    fn seeded_invalid_color_starts_at_black() {
        assert_eq!(rgb("red"), 0);
    }
}
