//! Uses the real screen, mouse and keyboard, with everything that QuickLingo downloads. Do not
//! touch the mouse while it runs:
//!
//!     cargo test --release --test live -- --ignored --nocapture

mod common;

use quicklingo::desk::{Desk, Event, Notice};
use quicklingo::layer::Layer;
use quicklingo::model::Model;
use quicklingo::paint::{CARD, Canvas, INK, Painter, Rect, Style};
use quicklingo::picture::Area;
use quicklingo::screen::{Screen, capture, mouse, use_real_dots};
use quicklingo::shortcut::Shortcut;
use quicklingo::store::Settings;
use quicklingo::system::create_window;
use quicklingo::tools::{Tools, default_folder};
use quicklingo::translator::Translator;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

const LEFT: &str = "The river had been rising for days when they walked down to the bank and saw how \
                    much of it had gone. What nobody ever told them was";
const RIGHT: &str = "that the whole town had been sold.";
fn wait(milliseconds: u64) {
    std::thread::sleep(Duration::from_millis(milliseconds));
}

fn key(key: VIRTUAL_KEY, down: bool) {
    let flags = if down {
        KEYBD_EVENT_FLAGS(0)
    } else {
        KEYEVENTF_KEYUP
    };
    let ki = KEYBDINPUT {
        wVk: key,
        dwFlags: flags,
        ..Default::default()
    };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

fn button(flags: MOUSE_EVENT_FLAGS) {
    let mi = MOUSEINPUT {
        dwFlags: flags,
        ..Default::default()
    };
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

fn point(x: i32, y: i32) {
    unsafe { SetCursorPos(x, y).unwrap() };
}

fn drag(from: (i32, i32), to: (i32, i32)) {
    point(from.0, from.1);
    wait(30);
    button(MOUSEEVENTF_LEFTDOWN);
    for i in 1..=8 {
        let between = |a: i32, b: i32| a + (b - a) * i / 8;
        point(between(from.0, to.0), between(from.1, to.1));
        wait(12);
    }
    button(MOUSEEVENTF_LEFTUP);
}

/// Lets the window of this thread work for a while.
fn listen(milliseconds: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(milliseconds) {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
        wait(5);
    }
}

/// Reads and translates with the best model.
fn tools() -> Arc<Tools> {
    let folder = default_folder().unwrap();
    let translator = Arc::new(Translator::new(folder.clone(), Model::Best));
    Arc::new(Tools::load(&folder, translator).unwrap())
}

/// Lets go of all keys and puts the mouse back if it was moved, even if the test fails.
struct Tidy(Option<(i32, i32)>);

impl Drop for Tidy {
    fn drop(&mut self) {
        for held in [VK_Q, VK_W, VK_MENU, VK_F24] {
            if unsafe { GetAsyncKeyState(held.0 as i32) } < 0 {
                key(held, false);
            }
        }
        if let Some((x, y)) = self.0 {
            let _ = unsafe { SetCursorPos(x, y) };
        }
    }
}

/// All windows of this test that are visible, with their places.
fn windows() -> Vec<(HWND, Area)> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == GetCurrentProcessId() && IsWindowVisible(window).as_bool() {
                let mut rect = RECT::default();
                let _ = GetWindowRect(window, &mut rect);
                let (from, to) = ((rect.left, rect.top), (rect.right, rect.bottom));
                let list = &mut *(list.0 as *mut Vec<(HWND, Area)>);
                list.push((window, Area::between(from, to)));
            }
            true.into()
        }
    }
    let mut list: Vec<(HWND, Area)> = Vec::new();
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) };
    list
}

/// Waits until something is true, and says how long that took.
fn until(what: &str, is_true: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_true() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never happened: {what}"
        );
        wait(5);
    }
    println!("{what}: {:?}", start.elapsed());
}

/// Takes a screenshot in which the cards can be seen, too.
fn shot(name: &str, page: HWND) {
    let set = |kind| {
        for (window, _) in windows().into_iter().filter(|(window, _)| *window != page) {
            let _ = unsafe { SetWindowDisplayAffinity(window, kind) };
        }
    };
    set(WDA_NONE);
    wait(60);
    let mut picture = capture(Screen::at((0, 0)).area).unwrap();
    set(WDA_EXCLUDEFROMCAPTURE);
    picture.dots.iter_mut().for_each(|dot| dot[3] = 255);
    common::save(name, &picture);
}

/// Holds a key down for a while. A real keyboard repeats it all the time.
fn hold(held: VIRTUAL_KEY, milliseconds: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(milliseconds) {
        key(held, true);
        wait(33);
    }
}

/// Uses only F24, which hardly any keyboard has, and a small page below the mouse. So this can run
/// while someone uses the computer.
#[test]
#[ignore = "shows something on the screen"]
fn a_card_stays_while_the_keys_are_held() {
    use_real_dots();
    let (x, y) = mouse();
    let _tidy = Tidy(None);
    let (width, height) = (420, 60);
    let painter = Painter::new().unwrap();
    let page = Canvas::draw(&painter, (width, height), 1.0, |paper| {
        paper.fill(Rect::new(0.0, 0.0, 420.0, 60.0), 0.0, CARD)?;
        let style = Style {
            size: 18.0,
            bold: false,
            color: INK,
            language: "en",
        };
        let text = "She keeps her savings in a small bank.";
        paper.write(&painter.block(text, style, 400.0)?, 40.0, 16.0)
    });
    let sheet = Layer::new().unwrap();
    let place = (x - width / 2, y - height / 2);
    sheet.show(&page.unwrap(), place).unwrap();
    let page = windows()[0].0;
    unsafe { SetWindowDisplayAffinity(page, WDA_NONE).unwrap() };

    let only = |key: VIRTUAL_KEY| Shortcut {
        ctrl: false,
        alt: false,
        shift: false,
        key: key.0,
    };
    let settings = Settings {
        language: "zh-TW".to_owned().into(),
        model: None,
        word: only(VK_F24),
        passage: only(VK_F23),
    };
    let desk = Desk::start(settings, |_| ()).unwrap();
    let tools = tools();
    tools.translator.start("zh-TW".to_owned().into()).unwrap();
    desk.send(Event::Tools(tools));

    let count = windows().len();
    hold(VK_F24, 400);
    until("the word", || windows().len() == count + 2);
    // Windows can report the keys again and again while they are held.
    let start = Instant::now();
    let mut gone = 0;
    while start.elapsed() < Duration::from_secs(2) {
        key(VK_F24, true);
        desk.send(Event::Word);
        wait(33);
        gone += (windows().len() != count + 2) as i32;
    }
    key(VK_F24, false);
    until("everything is gone", || windows().len() == count);
    assert_eq!(gone, 0, "the card was not there all the time");
    // It works again right after that.
    hold(VK_F24, 400);
    until("the word again", || windows().len() == count + 2);
    key(VK_F24, false);
    until("everything is gone", || windows().len() == count);
}

#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn words_and_passages_on_the_real_screen() {
    use_real_dots();
    let _tidy = Tidy(Some(mouse()));
    let painter = Painter::new().unwrap();
    // The page covers the whole screen, so that nothing else is read.
    let all = Screen::at((0, 0)).area;
    let page = Canvas::draw(&painter, (all.width(), all.height()), 1.0, |paper| {
        paper.fill(Rect::from_dots(all, 1.0), 0.0, CARD)?;
        for (text, x, y) in [(LEFT, 140.0, 360.0), (RIGHT, 800.0, 500.0)] {
            let style = Style {
                size: 18.0,
                bold: false,
                color: INK,
                language: "en",
            };
            paper.write(&painter.block(text, style, 420.0)?, x, y)?;
        }
        Ok(())
    });
    let sheet = Layer::new().unwrap();
    sheet.show(&page.unwrap(), (0, 0)).unwrap();
    let page = windows()[0].0;
    unsafe { SetWindowDisplayAffinity(page, WDA_NONE).unwrap() };

    let (tell, notices) = channel();
    let settings = Settings {
        language: "zh-TW".to_owned().into(),
        ..Settings::default()
    };
    let desk = Desk::start(settings, move |notice| {
        let _ = tell.send(notice);
    })
    .unwrap();
    let works = notices.recv().unwrap();
    assert_eq!(
        works,
        Notice::Shortcuts {
            word: true,
            passage: true
        }
    );
    let tools = tools();
    tools.translator.start("zh-TW".to_owned().into()).unwrap();
    desk.send(Event::Tools(tools));

    // Hold the keys and point at a word. Its card and its marker appear.
    let count = windows().len();
    // The card is the highest one of the small windows. It grows when the sentence arrives.
    let card = || {
        let small = windows().into_iter().filter(|(window, _)| *window != page);
        small
            .map(|(_, area)| area)
            .max_by_key(Area::height)
            .unwrap_or_default()
    };
    point(265, 400);
    key(VK_MENU, true);
    key(VK_Q, true);
    until("the first word", || windows().len() == count + 2);
    let waiting = card().height();
    until("its sentence", || card().height() > waiting);
    // Other words, without letting go of the keys.
    for x in [370, 210, 480] {
        let before = card().left;
        point(x, 400);
        until("the next word", || card().left != before);
        until("its sentence", || card().height() > waiting);
        wait(700);
    }
    shot("live-word", page);
    key(VK_Q, false);
    key(VK_MENU, false);
    until("everything is gone", || windows().len() == count);

    // Choose the two halves of a sentence, which are far apart.
    key(VK_MENU, true);
    key(VK_W, true);
    key(VK_W, false);
    key(VK_MENU, false);
    until("the covered screen", || windows().len() == count + 1);
    wait(150);
    shot("live-cover", page);
    drag((135, 412), (440, 440));
    until("the first piece", || windows().len() == count + 2);
    wait(900);
    // A click takes the whole paragraph.
    point(860, 513);
    button(MOUSEEVENTF_LEFTDOWN);
    button(MOUSEEVENTF_LEFTUP);
    wait(1500);
    shot("live-passage", page);
    // One more click on it removes it again.
    button(MOUSEEVENTF_LEFTDOWN);
    button(MOUSEEVENTF_LEFTUP);
    wait(900);
    shot("live-removed", page);
    key(VK_ESCAPE, true);
    key(VK_ESCAPE, false);
    until("everything is gone again", || windows().len() == count);

    // While the keys are held, the keyboard repeats them. The app in front must not notice.
    let (tell, heard) = channel();
    let app = create_window("App", WS_EX_TOPMOST, WS_POPUP, move |_, message, w, _| {
        if message == WM_KEYDOWN || message == WM_SYSKEYDOWN {
            let _ = tell.send(w.0 as u16);
        }
        None
    });
    let app = app.unwrap();
    unsafe {
        let _ = ShowWindow(app, SW_SHOW);
        let _ = SetForegroundWindow(app);
    }
    listen(200);
    assert_eq!(unsafe { GetForegroundWindow() }, app);
    key(VK_MENU, true);
    for _ in 0..10 {
        key(VK_Q, true);
        listen(30);
    }
    key(VK_Q, false);
    key(VK_MENU, false);
    listen(200);
    let heard: Vec<u16> = heard.try_iter().collect();
    println!("the app in front heard {heard:X?}");
    assert!(heard.contains(&VK_MENU.0) && !heard.contains(&VK_Q.0));
    unsafe { DestroyWindow(app).unwrap() };
}
