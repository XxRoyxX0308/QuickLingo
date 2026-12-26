//! Small helpers for talking to Windows.

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

/// The title of the hidden window that belongs to the running program.
pub const DESK: &str = "QuickLingo Desk";
/// Starts without a window.
pub const HIDDEN: &str = "--hidden";
const CLASS: PCWSTR = w!("QuickLingoWindow");

/// Opens the window of QuickLingo if it is running already, and returns whether it is.
pub fn open_running() -> bool {
    unsafe {
        let Ok(desk) = FindWindowW(CLASS, &HSTRING::from(DESK)) else {
            return false;
        };
        // Only the program that was started last may bring a window to the front.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        // The same as a click on its icon.
        let click = LPARAM(WM_LBUTTONUP as isize);
        PostMessageW(Some(desk), crate::tray::MESSAGE, WPARAM(0), click).is_ok()
    }
}

/// Gigabytes of memory that the computer has, and that its best graphics card has for itself.
pub fn memory() -> (f32, f32) {
    let gigabytes = |bytes: u64| bytes as f32 / (1u64 << 30) as f32;
    let mut computer = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let mut card = 0;
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut computer);
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let cards = (0..).map_while(|i| factory.EnumAdapters1(i).ok());
            let cards = cards.filter_map(|card| card.GetDesc1().ok());
            card = cards.map(|c| c.DedicatedVideoMemory).max().unwrap_or(0);
        }
    }
    (gigabytes(computer.ullTotalPhys), gigabytes(card as u64))
}

/// For problems that happen before there is a window.
pub fn complain(problem: &str) {
    unsafe {
        let problem = HSTRING::from(problem);
        MessageBoxW(None, &problem, w!("QuickLingo"), MB_OK | MB_ICONERROR);
    }
}

/// The place where Windows keeps what to start.
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("QuickLingo");

pub fn starts_with_windows() -> bool {
    let kind = RRF_RT_REG_SZ;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, kind, None, None, None) }.is_ok()
}

pub fn start_with_windows(on: bool) -> Result<()> {
    unsafe {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME).ok();
        }
        let program = std::env::current_exe()?;
        let command = format!("\"{}\" {HIDDEN}", program.display());
        let command: Vec<u16> = command.encode_utf16().chain([0]).collect();
        let (data, size) = (command.as_ptr().cast(), size_of_val(&command[..]) as u32);
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(data), size).ok()
    }
}

/// Makes a sentence for people out of an error of Windows.
pub fn explain(what: &str, error: &Error) -> String {
    // Windows has words for it too, but in the language of the computer.
    format!("{what}. Windows reports error {:08X}.", error.code().0)
}

/// Puts text on the clipboard.
pub fn copy(text: &str) -> Result<()> {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
        let place = GlobalLock(memory).cast::<u16>();
        place.copy_from_nonoverlapping(text.as_ptr(), text.len());
        let _ = GlobalUnlock(memory);
        OpenClipboard(None)?;
        let copied = EmptyClipboard()
            // From here on, the memory belongs to Windows.
            .and_then(|()| SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))));
        CloseClipboard()?;
        copied.map(|_| ())
    }
}

/// What a window does with the messages it gets. `None` leaves a message to Windows.
type OnMessage = dyn Fn(HWND, u32, WPARAM, LPARAM) -> Option<isize>;

/// Creates a hidden window without a size.
pub fn create_window(
    title: &str,
    extended: WINDOW_EX_STYLE,
    style: WINDOW_STYLE,
    on_message: impl Fn(HWND, u32, WPARAM, LPARAM) -> Option<isize> + 'static,
) -> Result<HWND> {
    // Two boxes, because a pointer to a function like this does not fit into a single number.
    let on_message: Box<Box<OnMessage>> = Box::new(Box::new(on_message));
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(pass_on),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_CROSS)?,
            ..Default::default()
        };
        // Fails from the second window on, since the class is there already.
        RegisterClassW(&class);
        let (class, title) = (class.lpszClassName, HSTRING::from(title));
        let instance = Some(instance.into());
        let window = CreateWindowExW(
            extended, class, &title, style, 0, 0, 0, 0, None, None, instance, None,
        )?;
        SetWindowLongPtrW(window, GWLP_USERDATA, Box::into_raw(on_message) as isize);
        Ok(window)
    }
}

unsafe extern "system" fn pass_on(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let on_message = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Box<OnMessage>;
        if on_message.is_null() {
            return DefWindowProcW(window, message, w, l);
        }
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            drop(Box::from_raw(on_message));
            return DefWindowProcW(window, message, w, l);
        }
        match (*on_message)(window, message, w, l) {
            Some(result) => LRESULT(result),
            None => DefWindowProcW(window, message, w, l),
        }
    }
}
