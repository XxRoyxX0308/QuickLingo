//! The small icon beside the clock, and its menu.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// The message that the window gets when something happens with the icon.
pub const MESSAGE: u32 = WM_APP + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Open,
    Quit,
}

/// Is gone when it is dropped.
pub struct Tray {
    window: HWND,
}

impl Tray {
    pub fn new(window: HWND) -> Tray {
        let tray = Tray { window };
        tray.show();
        tray
    }

    /// Also needed after the taskbar has crashed and starts again.
    pub fn show(&self) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = MESSAGE;
        data.hIcon = icon();
        for (to, from) in data.szTip.iter_mut().zip("QuickLingo".encode_utf16()) {
            *to = from;
        }
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            ..Default::default()
        }
    }

    /// Reacts to `MESSAGE`. Waits for a choice if the menu is opened.
    pub fn on_message(window: HWND, l: LPARAM) -> Option<Choice> {
        match l.0 as u32 {
            WM_LBUTTONUP => Some(Choice::Open),
            WM_RBUTTONUP => menu(window),
            _ => None,
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) };
    }
}

fn menu(window: HWND) -> Option<Choice> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let _ = AppendMenuW(menu, MF_STRING, 1, w!("Open QuickLingo"));
        let _ = AppendMenuW(menu, MF_STRING, 2, w!("Quit"));
        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        // Otherwise the menu stays open when people click somewhere else.
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let choice = TrackPopupMenu(menu, flags, mouse.x, mouse.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match choice.0 {
            1 => Some(Choice::Open),
            2 => Some(Choice::Quit),
            _ => None,
        }
    }
}

/// The one of the program. Tests do not have it.
fn icon() -> HICON {
    unsafe {
        let program = GetModuleHandleW(None).unwrap_or_default();
        let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        // The first icon in the program file has number 1.
        let name = PCWSTR(1 as _);
        let own = LoadImageW(
            Some(program.into()),
            name,
            IMAGE_ICON,
            width,
            height,
            LR_SHARED,
        );
        match own {
            Ok(icon) => HICON(icon.0),
            Err(_) => LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
        }
    }
}
