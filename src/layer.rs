//! Small windows that float above everything. The mouse goes through them, they never take the
//! keyboard, and screenshots do not show them.

use crate::paint::Canvas;
use crate::system::create_window;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

pub struct Layer {
    window: HWND,
}

impl Layer {
    pub fn new() -> Result<Layer> {
        let style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let window = create_window("QuickLingo", style, WS_POPUP, |_, _, _, _| None)?;
        // Otherwise QuickLingo would read its own words. Old versions of Windows cannot do this.
        let _ = unsafe { SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) };
        Ok(Layer { window })
    }

    /// Shows a picture at a place on the screen. Both change at the same moment.
    pub fn show(&self, canvas: &Canvas, (x, y): (i32, i32)) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let size = SIZE {
            cx: canvas.width,
            cy: canvas.height,
        };
        unsafe {
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&POINT { x, y }),
                Some(&size),
                Some(canvas.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
            // Other windows that are always on top may have come in front.
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags)
        }
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}
