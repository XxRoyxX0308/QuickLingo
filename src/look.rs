//! Looks up the word under the mouse, again and again, for as long as the keys are held.

use crate::Result;
use crate::bubble::Card;
use crate::desk::{Event, Mailbox};
use crate::lang::Language;
use crate::picture::Area;
use crate::screen::{self, Screen};
use crate::shortcut::Shortcut;
use crate::sight::Sight;
use crate::tools::Tools;
use crate::translator::{Stop, Translator};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The part of the screen around the mouse that is searched for text, on a normal screen.
const WIDTH: f32 = 1920.0;
const HEIGHT: f32 = 420.0;
/// How far the mouse may be away from the text, and from the end of the searched part.
const REACH: f32 = 14.0;
const MARGIN: f32 = 110.0;
/// How often to look again when the mouse stands still. A movie goes on.
const AGAIN: Duration = Duration::from_millis(300);
/// Text with fewer letters is hard to understand alone, such as the name of a button.
const SHORT: usize = 80;

pub struct Look {
    pub shortcut: Shortcut,
    pub language: Language,
    pub tools: Arc<Tools>,
    pub mailbox: Mailbox,
    pub session: u32,
}

/// A word that was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub word: String,
    /// Everything around the word, and the bytes of the word in there.
    pub text: String,
    pub place: Range<usize>,
    pub sentence: String,
    /// Other text on the screen, if the one around the word is short or stops in the middle.
    pub nearby: String,
    /// Where the word is on the screen. It has two parts if it goes on in the next line.
    pub areas: Vec<Area>,
}

impl Found {
    /// Whether it is still the same, even if some letters are read differently this time.
    fn is_same(&self, other: &Found) -> bool {
        let touches = |a: &Area, b: &Area| a.distance(b.center()) < 4.0;
        self.word == other.word
            && touches(&self.areas[0], &other.areas[0])
            && is_similar(&self.sentence, &other.sentence)
    }
}

/// Whether most of the words are the same.
fn is_similar(a: &str, b: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let words = text.split_whitespace();
        // Text without spaces is compared letter by letter.
        if text
            .chars()
            .filter(|c| crate::passage::is_dense(*c))
            .count()
            * 2
            > text.chars().count()
        {
            text.chars().map(String::from).collect()
        } else {
            words.map(str::to_owned).collect()
        }
    };
    let (a, b) = (words(a), words(b));
    let shared = a.iter().filter(|word| b.contains(word)).count();
    shared * 10 >= a.len().max(b.len()) * 6
}

/// Finds the word at a point on the screen.
pub fn find(tools: &Tools, sight: &Sight, point: (i32, i32), scale: f32) -> Result<Option<Found>> {
    let Some(number) = sight.passage_at(point, REACH * scale) else {
        return Ok(None);
    };
    let passage = sight.read(&tools.ocr, number)?;
    let Some(word) = passage.word_at(point) else {
        return Ok(None);
    };
    let sentence = passage.sentence_around(&word);
    let text = passage.text();
    let is_finished = passage.is_finished(&sentence);
    let nearby = if text.chars().count() < SHORT || !is_finished {
        sight.nearby(&tools.ocr, number)?
    } else {
        String::new()
    };
    Ok(Some(Found {
        word: passage.part(word.clone()),
        text,
        place: passage.bytes(&word),
        sentence: passage.part(sentence),
        nearby,
        areas: passage.areas(word),
    }))
}

impl Look {
    /// Works in the background, and sends an event when the keys are not held any more.
    pub fn start(self) {
        let over = Arc::new(Stop::default());
        let (shortcut, mailbox, session) = (self.shortcut, self.mailbox.clone(), self.session);
        let release = over.clone();
        // On its own, so that everything disappears at once, even in the middle of reading.
        std::thread::spawn(move || {
            while shortcut.is_held() {
                std::thread::sleep(Duration::from_millis(10));
            }
            release.stop();
            mailbox.send(Event::Done(session));
        });
        std::thread::spawn(move || {
            let mut answer = Arc::new(Stop::default());
            if let Err(error) = self.run(&over, &mut answer) {
                let (x, y) = screen::mouse();
                let card = Card {
                    note: error,
                    ..Card::default()
                };
                self.say(card, vec![Area::new(x, y, 1, 1)]);
            }
            answer.stop();
        });
    }

    fn say(&self, card: Card, areas: Vec<Area>) {
        self.mailbox.send(Event::Say {
            session: self.session,
            about: areas[0],
            marks: areas,
            card,
        });
    }

    fn run(&self, over: &Stop, answer: &mut Arc<Stop>) -> Result<()> {
        let mut sight: Option<Sight> = None;
        let mut shown: Option<Found> = None;
        let mut last = (screen::mouse(), None::<Instant>);
        while !over.is_stopped() {
            let mouse = screen::mouse();
            if last.0 == mouse && last.1.is_some_and(|time| time.elapsed() < AGAIN) {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            last = (mouse, Some(Instant::now()));
            let screen = Screen::at(mouse);
            let area = match &sight {
                Some(sight) if is_well_inside(mouse, sight.area, &screen) => sight.area,
                _ => around(mouse, &screen),
            };
            let picture = screen::capture(area)?;
            if !sight.as_ref().is_some_and(|s| s.is_showing(&picture, area)) {
                let ocr = &self.tools.ocr;
                let new = Sight::new(ocr, picture, area, screen.scale, sight.as_ref())?;
                sight = Some(new);
            }
            let Some(sight) = &sight else { continue };
            // The mouse may have moved on in the meantime.
            let mouse = screen::mouse();
            let Some(found) = find(&self.tools, sight, mouse, screen.scale)? else {
                continue;
            };
            if shown.as_ref().is_some_and(|shown| shown.is_same(&found)) {
                continue;
            }
            answer.stop();
            *answer = Arc::default();
            self.answer(found.clone(), answer.clone());
            shown = Some(found);
        }
        Ok(())
    }

    /// Shows the word right away, and adds what it means as soon as that is known.
    fn answer(&self, found: Found, stop: Arc<Stop>) {
        let look = Look {
            tools: self.tools.clone(),
            mailbox: self.mailbox.clone(),
            ..*self
        };
        std::thread::spawn(move || {
            let mut card = Card {
                word: found.word.clone(),
                busy: true,
                note: waiting(&look.tools.translator),
                ..Card::default()
            };
            let say = |card: &Card| {
                if !stop.is_stopped() {
                    look.say(card.clone(), found.areas.clone());
                }
            };
            say(&card);
            if let Err(error) = look.ask(&found, &stop, &mut card, &say) {
                card.note = error;
            }
            card.busy = false;
            say(&card);
        });
    }

    fn ask(&self, found: &Found, stop: &Stop, card: &mut Card, say: &dyn Fn(&Card)) -> Result<()> {
        let (translator, language) = (&self.tools.translator, self.language.for_model());
        let (text, place) = (&found.text, found.place.clone());
        translator.explain(text, place, &found.nearby, language, stop, |meaning| {
            card.meaning = meaning.to_owned();
            card.note.clear();
            say(card);
        })?;
        if stop.is_stopped() || found.sentence.chars().count() <= found.word.chars().count() + 2 {
            return Ok(());
        }
        let context = [found.nearby.as_str(), text.as_str()].join("\n");
        let context = context.trim();
        let context = if context == found.sentence {
            ""
        } else {
            context
        };
        translator.translate(&found.sentence, context, language, stop, |sentence| {
            card.sentence = sentence.to_owned();
            say(card);
        })?;
        Ok(())
    }
}

/// What to say if a translation takes longer than usual.
pub fn waiting(translator: &Translator) -> String {
    if translator.is_resting() {
        "The translator is waking up. This takes a few seconds.".to_owned()
    } else {
        String::new()
    }
}

/// The part of the screen to search.
fn around((x, y): (i32, i32), screen: &Screen) -> Area {
    let [width, height] = [WIDTH, HEIGHT].map(|side| (side * screen.scale) as i32);
    let all = screen.area;
    let left = (x - width / 2).min(all.right - width).max(all.left);
    let top = (y - height / 2).min(all.bottom - height).max(all.top);
    Area::new(left, top, width, height).cut_to(all)
}

/// Whether there is enough space around the mouse, or the screen ends there anyway.
fn is_well_inside((x, y): (i32, i32), area: Area, screen: &Screen) -> bool {
    let (margin, all) = ((MARGIN * screen.scale) as i32, screen.area);
    area.contains((x, y))
        && (x - area.left >= margin || area.left == all.left)
        && (area.right - x >= margin || area.right == all.right)
        && (y - area.top >= margin || area.top == all.top)
        && (area.bottom - y >= margin || area.bottom == all.bottom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_searched_part_stays_on_the_screen() {
        let screen = Screen {
            area: Area::new(1920, 0, 2560, 1440),
            scale: 1.0,
        };
        let area = around((1950, 1400), &screen);
        assert_eq!(area, Area::new(1920, 1020, 1920, 420));
        assert!(is_well_inside((1950, 1400), area, &screen));
        // Close to the upper end, there could be more to see above.
        assert!(!is_well_inside((1950, 1100), area, &screen));
        // On a small screen, it is all of it.
        let screen = Screen {
            area: Area::new(0, 0, 1280, 400),
            scale: 1.0,
        };
        assert_eq!(around((600, 10), &screen), screen.area);
    }

    #[test]
    fn small_reading_mistakes_change_nothing() {
        let sentence = "You can't just table the motion and expect everyone to let it slide.";
        let again = "You can't just tab1e the motion and expect everyone to let it slide,";
        assert!(is_similar(sentence, again));
        assert!(!is_similar(sentence, "You should let it go."));
        assert!(is_similar("彼は夢を追いかけた。", "彼は夢を迫いかけた"));
        assert!(!is_similar("彼は夢を追いかけた。", "私は学生です。"));
    }
}
