//! Lets people choose a passage on a still picture of the screen. The picture stays even if a
//! movie goes on behind it. A passage can have several pieces, in different places.

use crate::Result;
use crate::bubble::Card;
use crate::desk::{Event, Mailbox};
use crate::lang::Language;
use crate::look::waiting;
use crate::paint::*;
use crate::passage::{Passage, join};
use crate::picture::{Area, Picture};
use crate::screen::{self, Screen};
use crate::sight::Sight;
use crate::system::{create_window, explain};
use crate::tools::Tools;
use crate::translator::Stop;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Interface;

const HINT: &str = "Drag over text, or click a paragraph  \u{B7}  Esc closes";
const NOTE: &str = "Drag over more text to add it  \u{B7}  Ctrl+C copies  \u{B7}  Esc closes";
const NOTHING: &str = "There is no text here that QuickLingo can read.";
/// Moving the mouse less than this is a click.
const CLICK: i32 = 6;

/// What people do with the mouse and the keyboard. Places are those on the screen.
#[derive(Clone, Copy, Debug)]
pub enum Input {
    Press((i32, i32)),
    Move((i32, i32)),
    Release((i32, i32)),
    Copy,
    Close,
    Paint,
}

/// A piece of the passage: everything inside a box, or the whole paragraph at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Box(Area),
    Point((i32, i32)),
}

impl Piece {
    fn area(&self) -> Area {
        match *self {
            Piece::Box(area) => area,
            Piece::Point((x, y)) => Area::new(x, y, 1, 1),
        }
    }
}

/// The pieces to translate. Stopped as soon as others are chosen.
type Request = (Vec<Piece>, Arc<Stop>);

pub struct Pick {
    window: HWND,
    target: ID2D1HwndRenderTarget,
    background: ID2D1Bitmap,
    hint: Block,
    screen: Screen,
    pieces: Vec<Piece>,
    /// Where the words of each piece are, as soon as they have been read.
    marks: Vec<Vec<Area>>,
    /// Start and end of the box that is being drawn.
    drag: Option<((i32, i32), (i32, i32))>,
    requests: Sender<Request>,
    stop: Arc<Stop>,
}

impl Pick {
    /// Covers the screen that the mouse is on.
    pub fn open(
        painter: &Painter,
        tools: Arc<Tools>,
        language: Language,
        mailbox: Mailbox,
        session: u32,
    ) -> Result<Pick> {
        let screen = Screen::at(screen::mouse());
        let picture = screen::capture(screen.area)?;
        let failed = |error| explain("Could not cover the screen", &error);
        let window = open_window(screen.area, mailbox.clone()).map_err(failed)?;
        let made = make_target(painter, window, &picture, screen.scale).map_err(failed);
        let (target, background, hint) = match made {
            Ok(made) => made,
            Err(error) => {
                let _ = unsafe { DestroyWindow(window) };
                return Err(error);
            }
        };
        let (requests, work) = channel();
        let worker = Worker {
            tools,
            language,
            mailbox,
            session,
        };
        std::thread::spawn(move || worker.run(picture, screen, work));
        let pick = Pick {
            window,
            target,
            background,
            hint,
            screen,
            pieces: Vec::new(),
            marks: Vec::new(),
            drag: None,
            requests,
            stop: Arc::default(),
        };
        // Painted before it is shown, so that nothing flashes.
        pick.paint();
        unsafe {
            let _ = ShowWindow(window, SW_SHOW);
            // Allowed, because a shortcut has just been pressed.
            let _ = SetForegroundWindow(window);
        }
        Ok(pick)
    }

    pub fn press(&mut self, point: (i32, i32)) {
        unsafe { SetCapture(self.window) };
        self.drag = Some((point, point));
    }

    pub fn move_to(&mut self, point: (i32, i32)) {
        if let Some((_, end)) = &mut self.drag {
            *end = point;
            self.paint();
        }
    }

    /// Returns whether the passage has changed.
    pub fn release(&mut self, point: (i32, i32)) -> bool {
        let _ = unsafe { ReleaseCapture() };
        let Some((start, _)) = self.drag.take() else {
            return false;
        };
        let area = Area::between(start, point);
        if area.width().max(area.height()) >= (CLICK as f32 * self.screen.scale) as i32 {
            self.pieces.push(Piece::Box(area));
        } else if let Some(piece) = self.piece_at(point) {
            self.pieces.remove(piece);
        } else {
            self.pieces.push(Piece::Point(point));
        }
        self.request();
        true
    }

    fn piece_at(&self, point: (i32, i32)) -> Option<usize> {
        (0..self.pieces.len()).find(|&i| {
            let marks = self.marks.get(i).into_iter().flatten();
            self.pieces[i].area().contains(point) || marks.into_iter().any(|m| m.contains(point))
        })
    }

    fn request(&mut self) {
        self.stop.stop();
        self.stop = Arc::default();
        // The old marks stay until the new ones are there.
        self.marks.truncate(self.pieces.len());
        let _ = self.requests.send((self.pieces.clone(), self.stop.clone()));
        self.paint();
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Takes the places of the words that were read. Pieces without any text disappear.
    pub fn mark(&mut self, pieces: &[Piece], marks: Vec<Vec<Area>>) {
        if self.pieces != pieces {
            return;
        }
        self.marks = marks;
        let mut has_text = self.marks.iter().map(|marks| !marks.is_empty());
        self.pieces.retain(|_| has_text.next().unwrap_or(true));
        self.marks.retain(|marks| !marks.is_empty());
        self.paint();
    }

    pub fn paint(&self) {
        // This only fails if the graphics card has a problem. The next time may work.
        let _ = self.try_paint();
        let _ = unsafe { ValidateRect(Some(self.window), None) };
    }

    fn try_paint(&self) -> windows::core::Result<()> {
        let paper = Paper {
            target: &self.target,
        };
        let (scale, all) = (self.screen.scale, self.screen.area);
        let place = |area: Area| Rect::from_dots(area.shift(-all.left, -all.top), scale);
        let whole = place(all);
        let show = |area: Rect| unsafe {
            let area = area.to_d2d();
            let exact = D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR;
            self.target
                .DrawBitmap(&self.background, Some(&area), 1.0, exact, Some(&area));
        };
        unsafe { self.target.BeginDraw() };
        let draw = || -> windows::core::Result<()> {
            show(whole);
            paper.fill(whole, 0.0, INK.fade(0.45))?;
            let drag = self.drag.map(|(from, to)| Area::between(from, to));
            let boxes = self.pieces.iter().filter_map(|piece| match piece {
                Piece::Box(area) => Some(*area),
                Piece::Point(_) => None,
            });
            for area in boxes.chain(drag) {
                show(place(area));
                paper.frame(place(area), 2.0, 1.5, MARKER)?;
            }
            for mark in self.marks.iter().flatten() {
                show(place(*mark));
                paper.fill(place(*mark), 2.0, MARKER.fade(0.38))?;
            }
            if self.pieces.is_empty() && self.drag.is_none() {
                let width = self.hint.width + 32.0;
                let left = ((whole.right - width) / 2.0).round();
                let card = Rect::new(left, 28.0, width, self.hint.height + 18.0);
                paper.fill(card, 6.0, CARD)?;
                paper.write(&self.hint, left + 16.0, 37.0)?;
            }
            Ok(())
        };
        let drawn = draw();
        unsafe { self.target.EndDraw(None, None)? };
        drawn
    }
}

impl Drop for Pick {
    fn drop(&mut self) {
        self.stop.stop();
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

fn open_window(area: Area, mailbox: Mailbox) -> windows::core::Result<HWND> {
    // The left upper corner of the window is that of the screen.
    let point = move |l: LPARAM| {
        let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
        (area.left + x, area.top + y)
    };
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let window = create_window("QuickLingo", style, WS_POPUP, move |_, message, w, l| {
        let is_ctrl_down = || unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let input = match message {
            WM_LBUTTONDOWN => Input::Press(point(l)),
            WM_MOUSEMOVE => Input::Move(point(l)),
            WM_LBUTTONUP => Input::Release(point(l)),
            WM_RBUTTONUP | WM_CLOSE | WM_KILLFOCUS => Input::Close,
            WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => Input::Close,
            WM_KEYDOWN if w.0 == 'C' as usize && is_ctrl_down() => Input::Copy,
            WM_PAINT => Input::Paint,
            WM_ERASEBKGND => return Some(1),
            _ => return None,
        };
        mailbox.send(Event::Input(input));
        // Until it has been painted, Windows would ask for it again and again.
        (message != WM_PAINT).then_some(0)
    })?;
    unsafe {
        let (width, height) = (area.width(), area.height());
        let flags = SWP_NOACTIVATE;
        SetWindowPos(window, None, area.left, area.top, width, height, flags)?;
    }
    Ok(window)
}

fn make_target(
    painter: &Painter,
    window: HWND,
    picture: &Picture,
    scale: f32,
) -> windows::core::Result<(ID2D1HwndRenderTarget, ID2D1Bitmap, Block)> {
    let format = D2D1_PIXEL_FORMAT {
        format: DXGI_FORMAT_B8G8R8A8_UNORM,
        alphaMode: D2D1_ALPHA_MODE_IGNORE,
    };
    let dpi = 96.0 * scale;
    let properties = D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: format,
        dpiX: dpi,
        dpiY: dpi,
        ..Default::default()
    };
    let size = D2D_SIZE_U {
        width: picture.width as u32,
        height: picture.height as u32,
    };
    let for_window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd: window,
        pixelSize: size,
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };
    let for_bitmap = D2D1_BITMAP_PROPERTIES {
        pixelFormat: format,
        dpiX: dpi,
        dpiY: dpi,
    };
    let style = Style {
        size: 15.0,
        bold: false,
        color: INK,
        language: "en",
    };
    unsafe {
        let target = painter
            .factory()
            .CreateHwndRenderTarget(&properties, &for_window)?;
        let (dots, row) = (picture.dots.as_ptr().cast(), size.width * 4);
        let bitmap = target.cast::<ID2D1RenderTarget>()?;
        let bitmap = bitmap.CreateBitmap(size, Some(dots), row, &for_bitmap)?;
        Ok((target, bitmap, painter.block(HINT, style, 900.0)?))
    }
}

/// Reads and translates in the background.
struct Worker {
    tools: Arc<Tools>,
    language: Language,
    mailbox: Mailbox,
    session: u32,
}

impl Worker {
    fn run(&self, picture: Picture, screen: Screen, requests: Receiver<Request>) {
        // Starts before anything is chosen, which saves time later.
        let sight = Sight::new(&self.tools.ocr, picture, screen.area, screen.scale, None);
        for (pieces, stop) in requests {
            if stop.is_stopped() || pieces.is_empty() {
                continue;
            }
            let last = pieces[pieces.len() - 1].area();
            let done = match &sight {
                Ok(sight) => self.work(sight, &pieces, screen.scale, &stop),
                Err(error) => Err(error.clone()),
            };
            if let Err(error) = done {
                self.say(&stop, last, &note(&error));
            }
        }
    }

    fn work(&self, sight: &Sight, pieces: &[Piece], scale: f32, stop: &Stop) -> Result<()> {
        let mut passages = Vec::new();
        let mut marks = Vec::new();
        for &piece in pieces {
            let read = read(&self.tools, sight, piece, scale)?;
            marks.push(read.iter().flat_map(Passage::all_areas).collect::<Vec<_>>());
            passages.extend(read);
        }
        let last = marks[marks.len() - 1].iter().copied();
        let about = last.reduce(|a, b| a.join(b));
        self.mailbox.send(Event::Marks {
            session: self.session,
            pieces: pieces.to_vec(),
            marks,
        });
        let Some(about) = about else {
            // The other pieces are translated already.
            self.say(stop, pieces[pieces.len() - 1].area(), &note(NOTHING));
            return Ok(());
        };
        let mut card = Card {
            busy: true,
            note: waiting(&self.tools.translator),
            ..Card::default()
        };
        self.say(stop, about, &card);
        let text = join(&passages);
        let (translator, language) = (&self.tools.translator, self.language.for_model());
        translator.translate(&text, "", language, stop, |translation| {
            card.meaning = translation.to_owned();
            card.note.clear();
            self.say(stop, about, &card);
        })?;
        card.busy = false;
        card.note = NOTE.to_owned();
        self.say(stop, about, &card);
        Ok(())
    }

    fn say(&self, stop: &Stop, about: Area, card: &Card) {
        if !stop.is_stopped() {
            self.mailbox.send(Event::Say {
                session: self.session,
                card: card.clone(),
                about,
                marks: Vec::new(),
            });
        }
    }
}

fn note(text: &str) -> Card {
    Card {
        note: text.to_owned(),
        ..Card::default()
    }
}

/// Reads one piece. A box can hold parts of several passages.
pub fn read(tools: &Tools, sight: &Sight, piece: Piece, scale: f32) -> Result<Vec<Passage>> {
    let passages = match piece {
        Piece::Point(point) => {
            let passage = sight.passage_at(point, CLICK as f32 * 2.0 * scale);
            passage
                .into_iter()
                .map(|i| sight.read(&tools.ocr, i))
                .collect::<Result<Vec<_>>>()?
        }
        Piece::Box(area) => (0..sight.count())
            .filter(|&i| sight.is_touching(i, area))
            .map(|i| Ok(sight.read(&tools.ocr, i)?.inside(area)))
            .collect::<Result<Vec<_>>>()?,
    };
    Ok(passages.into_iter().filter(|p| !p.is_empty()).collect())
}
