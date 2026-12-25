//! The screens, what is on them, and where the mouse is. All places are in real dots.

use crate::Result;
use crate::picture::{Area, Picture};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Without this, Windows would tell scaled places and show blurry windows. Call it first.
pub fn use_real_dots() {
    // Fails if it is set already, which is fine.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn mouse() -> (i32, i32) {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub area: Area,
    /// 1.0 for a normal screen, and more for a dense one.
    pub scale: f32,
}

impl Screen {
    /// The screen that a point is on, or the closest one.
    pub fn at((x, y): (i32, i32)) -> Screen {
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let (mut dpi, mut same) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            let area = info.rcMonitor;
            Screen {
                area: Area {
                    left: area.left,
                    top: area.top,
                    right: area.right,
                    bottom: area.bottom,
                },
                scale: dpi as f32 / 96.0,
            }
        }
    }
}

/// Copies what is visible in an area of the screen.
pub fn capture(area: Area) -> Result<Picture> {
    let (width, height) = (area.width(), area.height());
    if width <= 0 || height <= 0 {
        return Err("There is no screen here.".to_owned());
    }
    let mut dots = vec![[0u8; 4]; (width * height) as usize];
    let copied = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(memory, bitmap.into());
        let (x, y) = (area.left, area.top);
        let copied = BitBlt(memory, 0, 0, width, height, Some(screen), x, y, SRCCOPY);
        SelectObject(memory, before);
        let mut info = bitmap_info(width, height);
        let rows = GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            Some(dots.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied.is_ok() && rows == height
    };
    if copied {
        Ok(Picture::new(width as usize, height as usize, dots))
    } else {
        Err("Windows does not let QuickLingo see the screen right now.".to_owned())
    }
}

/// Describes a picture with the first row at the top.
pub fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}
