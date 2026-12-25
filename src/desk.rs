//! Everything that happens outside of the window of QuickLingo: the shortcuts, the cards with
//! translations, choosing a passage, and the icon beside the clock. It runs in a thread of its
//! own, so that nothing has to wait for the window.

use crate::bubble::{Bubble, Card};
use crate::look::Look;
use crate::pick::{Input, Pick, Piece};
use crate::picture::Area;
use crate::screen;
use crate::shortcut::Shortcut;
use crate::store::Settings;
use crate::system::{DESK, copy, create_window, explain};
use crate::tools::Tools;
use crate::translator::Stop;
use crate::tray::{self, Choice, Tray};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Something that happened.
pub enum Event {
    /// A shortcut was pressed.
    Word,
    Passage,
    /// Something to show, beside `about`. Ignored if the session is over.
    Say {
        session: u32,
        card: Card,
        about: Area,
        marks: Vec<Area>,
    },
    /// Where the words of a chosen passage are.
    Marks {
        session: u32,
        pieces: Vec<Piece>,
        marks: Vec<Vec<Area>>,
    },
    /// The keys of a shortcut are not held any more.
    Released,
    /// A problem was shown long enough.
    Done(u32),
    /// While a passage is chosen.
    Input(Input),
    Tray(Choice),
    TaskbarStarted,
    Settings(Settings),
    /// Switches the shortcuts off while new ones are chosen, and on again.
    Shortcuts(bool),
    Tools(Arc<Tools>),
    Stop,
}

/// What the window has to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Whether each shortcut works. One that another app uses does not.
    Shortcuts {
        word: bool,
        passage: bool,
    },
    Open,
    Quit,
}

/// Brings events to the desk, from any thread.
#[derive(Clone)]
pub struct Mailbox {
    sender: Sender<Event>,
    /// The handle of the window that wakes the desk up.
    window: isize,
}

impl Mailbox {
    pub fn send(&self, event: Event) {
        let _ = self.sender.send(event);
        let window = Some(HWND(self.window as _));
        let _ = unsafe { PostMessageW(window, WM_NULL, WPARAM(0), LPARAM(0)) };
    }
}

/// Stops when it is dropped.
pub struct Desk {
    mailbox: Mailbox,
    thread: Option<JoinHandle<()>>,
}

const WORD: i32 = 1;
const PASSAGE: i32 = 2;

impl Desk {
    pub fn start(
        settings: Settings,
        notify: impl Fn(Notice) + Send + 'static,
    ) -> crate::Result<Desk> {
        let (ready, wait) = channel();
        let thread = std::thread::spawn(move || {
            let (sender, events) = channel();
            match open(sender) {
                Ok((mailbox, bubble)) => {
                    let _ = ready.send(Ok(mailbox.clone()));
                    let window = HWND(mailbox.window as _);
                    let mut work = Work {
                        tray: Tray::new(window),
                        window,
                        mailbox,
                        settings,
                        notify: Box::new(notify),
                        tools: None,
                        bubble,
                        session: 0,
                        pick: None,
                        look: None,
                        held: false,
                        said: String::new(),
                    };
                    work.register();
                    work.run(&events);
                }
                Err(error) => drop(ready.send(Err(error))),
            }
        });
        let failed = |error| explain("QuickLingo cannot start", &error);
        let mailbox = wait.recv().expect("the thread answers").map_err(failed)?;
        Ok(Desk {
            mailbox,
            thread: Some(thread),
        })
    }

    pub fn send(&self, event: Event) {
        self.mailbox.send(event);
    }

    pub fn mailbox(&self) -> Mailbox {
        self.mailbox.clone()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.mailbox.send(Event::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Opens the hidden window that gets the shortcuts and the clicks on the icon.
fn open(sender: Sender<Event>) -> windows::core::Result<(Mailbox, Bubble)> {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let taskbar = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let own = sender.clone();
    let style = WS_EX_TOOLWINDOW;
    let window = create_window(DESK, style, WS_POPUP, move |window, message, w, l| {
        let event = match message {
            WM_HOTKEY if w.0 as i32 == WORD => Event::Word,
            WM_HOTKEY => Event::Passage,
            tray::MESSAGE => Event::Tray(Tray::on_message(window, l)?),
            _ if message == taskbar => Event::TaskbarStarted,
            _ => return None,
        };
        let _ = own.send(event);
        Some(0)
    })?;
    let window = window.0 as isize;
    Ok((Mailbox { sender, window }, Bubble::new()?))
}

struct Work {
    window: HWND,
    tray: Tray,
    mailbox: Mailbox,
    settings: Settings,
    notify: Box<dyn Fn(Notice)>,
    /// `None` until they are downloaded and loaded.
    tools: Option<Arc<Tools>>,
    bubble: Bubble,
    /// Counts up every time a shortcut is used. What belongs to an earlier one comes too late.
    session: u32,
    pick: Option<Pick>,
    /// Stops looking up words, while that is going on.
    look: Option<Arc<Stop>>,
    /// Whether the keys of a shortcut are still held.
    held: bool,
    /// The latest translation, for copying it.
    said: String,
}

impl Work {
    fn run(&mut self, events: &Receiver<Event>) {
        let mut message = MSG::default();
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            for event in events.try_iter() {
                if matches!(event, Event::Stop) {
                    self.close();
                    let _ = unsafe { DestroyWindow(self.window) };
                    return;
                }
                self.handle(event);
            }
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Word => {
                // While a passage is chosen, the screen is covered.
                if self.press(self.settings.word)
                    && self.pick.is_none()
                    && let Some(tools) = self.begin(self.settings.word)
                {
                    let look = Look {
                        language: self.settings.language,
                        tools,
                        mailbox: self.mailbox.clone(),
                        session: self.session,
                    };
                    let over = Arc::<Stop>::default();
                    look.start(over.clone());
                    self.look = Some(over);
                }
            }
            Event::Passage => {
                if !self.press(self.settings.passage) {
                    return;
                }
                // The same keys also close it.
                if self.pick.is_some() {
                    self.close();
                } else if let Some(tools) = self.begin(self.settings.passage) {
                    let mailbox = self.mailbox.clone();
                    let painter = self.bubble.painter();
                    let language = self.settings.language;
                    match Pick::open(painter, tools, language, mailbox, self.session) {
                        Ok(pick) => self.pick = Some(pick),
                        Err(error) => self.complain(error, self.settings.passage),
                    }
                }
            }
            Event::Say {
                session,
                card,
                about,
                marks,
            } => {
                if session == self.session {
                    let language = self.settings.language.code();
                    // Without a card there is nothing to be done but to go on.
                    let _ = self.bubble.mark(&marks);
                    let _ = self.bubble.show(&card, about, language);
                    self.said = card.meaning;
                }
            }
            Event::Marks {
                session,
                pieces,
                marks,
            } => {
                if session == self.session
                    && let Some(pick) = &mut self.pick
                {
                    pick.mark(&pieces, marks);
                }
            }
            Event::Released => {
                self.held = false;
                if self.look.is_some() {
                    self.close();
                }
            }
            Event::Done(session) => {
                if session == self.session {
                    self.close();
                }
            }
            Event::Input(input) => self.input(input),
            Event::Tray(Choice::Open) => (self.notify)(Notice::Open),
            Event::Tray(Choice::Quit) => (self.notify)(Notice::Quit),
            Event::TaskbarStarted => self.tray.show(),
            Event::Settings(settings) => {
                self.settings = settings;
                self.register();
            }
            Event::Shortcuts(true) => self.register(),
            Event::Shortcuts(false) => self.unregister(),
            Event::Tools(tools) => self.tools = Some(tools),
            Event::Stop => {}
        }
    }

    fn input(&mut self, input: Input) {
        let Some(pick) = &mut self.pick else { return };
        match input {
            Input::Press(point) => pick.press(point),
            Input::Move(point) => pick.move_to(point),
            Input::Release(point) => {
                if pick.release(point) && pick.is_empty() {
                    self.bubble.hide();
                    self.said.clear();
                }
            }
            Input::Copy => {
                if !self.said.is_empty() && copy(&self.said).is_ok() {
                    self.close();
                }
            }
            Input::Close => self.close(),
            Input::Paint => pick.paint(),
        }
    }

    /// Returns whether the keys were really pressed. The keyboard repeats keys that are held, and
    /// Windows can take that for the next time.
    fn press(&mut self, shortcut: Shortcut) -> bool {
        if self.held {
            return false;
        }
        self.held = true;
        shortcut.keep_menus_closed();
        let mailbox = self.mailbox.clone();
        std::thread::spawn(move || {
            while shortcut.is_held() {
                std::thread::sleep(Duration::from_millis(10));
            }
            mailbox.send(Event::Released);
        });
        true
    }

    /// Starts something new, if everything for it is there.
    fn begin(&mut self, shortcut: Shortcut) -> Option<Arc<Tools>> {
        self.close();
        if self.tools.is_none() {
            let text = "QuickLingo is not ready yet. Its window shows what is missing.";
            self.complain(text.to_owned(), shortcut);
        }
        self.tools.clone()
    }

    /// Shows a problem beside the mouse, until the keys are let go.
    fn complain(&mut self, problem: String, shortcut: Shortcut) {
        let (x, y) = screen::mouse();
        let card = Card {
            note: problem,
            ..Card::default()
        };
        let _ = self.bubble.show(&card, Area::new(x, y, 1, 1), "en");
        let (mailbox, session) = (self.mailbox.clone(), self.session);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            while shortcut.is_held() {
                std::thread::sleep(Duration::from_millis(50));
            }
            mailbox.send(Event::Done(session));
        });
    }

    /// Everything disappears from the screen, and what is still on its way comes too late.
    fn close(&mut self) {
        self.session += 1;
        self.pick = None;
        if let Some(look) = self.look.take() {
            look.stop();
        }
        self.bubble.hide();
        self.said.clear();
    }

    fn unregister(&self) {
        Shortcut::unregister(self.window, WORD);
        Shortcut::unregister(self.window, PASSAGE);
    }

    fn register(&self) {
        self.unregister();
        (self.notify)(Notice::Shortcuts {
            word: self.settings.word.register(self.window, WORD),
            passage: self.settings.passage.register(self.window, PASSAGE),
        });
    }
}
