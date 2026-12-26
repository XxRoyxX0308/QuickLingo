//! The card with the translation, right beside the word or passage it is about.

use crate::layer::Layer;
use crate::paint::*;
use crate::passage::is_dense;
use crate::picture::Area;
use crate::screen::Screen;
use std::ops::Range;
use windows::core::Result;

/// What the card says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// The word as it is on the screen. Passages have none.
    pub word: String,
    /// What the word means here, or the translation of the passage.
    pub meaning: String,
    /// Whether the meaning is still being checked.
    pub guess: bool,
    /// The translation of the part of the sentence that the word is in.
    pub sentence: String,
    /// A small line at the end, such as which keys work.
    pub note: String,
    /// Whether more text is on its way.
    pub busy: bool,
}

/// Lengths on a normal screen.
const WIDEST_WORD: f32 = 380.0;
const WIDEST_PASSAGE: f32 = 560.0;
/// More lines of a sentence are too much to read in passing.
const LINES: usize = 2;
const EDGE: f32 = 14.0;
const CORNER: f32 = 6.0;
const SHADOW: f32 = 10.0;
/// Between the card and what it is about.
const GAP: f32 = 6.0;
/// The mouse pointer hangs down from the place it points at.
const POINTER: f32 = 22.0;

impl Card {
    /// Where the translation of the sentence has the meaning of the word, in bytes.
    pub fn meaning_below(&self) -> Option<Range<usize>> {
        let below = self.sentence.to_lowercase();
        // In a few languages, small letters can have another length.
        if below.len() != self.sentence.len() {
            return None;
        }
        // There can be several, such as "shore, bank".
        let meanings = self.meaning.split(['/', ',', ';', '，', '、', '；']);
        let mut meanings = meanings.map(|text| text.trim().to_lowercase());
        meanings.find_map(|meaning| {
            let is_dense_text = meaning.contains(is_dense);
            let is_long = meaning.chars().count() >= if is_dense_text { 2 } else { 3 };
            let start = below.find(&meaning).filter(|_| is_long)?;
            // Not in the middle of another word.
            let before = below[..start].chars().next_back();
            let is_new = before.is_none_or(|c| !c.is_alphanumeric() || is_dense(c));
            is_new.then_some(start..start + meaning.len())
        })
    }

    /// Draws the card. `language` is the one it is translated to.
    pub fn draw(&self, painter: &Painter, language: &str, scale: f32) -> Result<Canvas> {
        let is_word = !self.word.is_empty();
        let widest = if is_word { WIDEST_WORD } else { WIDEST_PASSAGE };
        let style = |size, bold, color| Style {
            size,
            bold,
            color,
            language,
        };
        let block = |text: &str, style: Style| {
            let text = text.trim();
            if text.is_empty() {
                Ok(None)
            } else {
                painter.block(text, style, widest).map(Some)
            }
        };
        let waits = self.busy && self.meaning.is_empty();
        let meaning = if waits { "\u{2026}" } else { &self.meaning };
        let word = block(&self.word, style(14.0, true, INK_SOFT))?;
        let meaning = if is_word {
            let color = if self.guess { INK_SOFT } else { INK };
            block(meaning, style(21.0, true, color))?
        } else {
            block(meaning, style(16.0, false, INK))?
        };
        let sentence = if self.sentence.is_empty() {
            None
        } else {
            let style = style(14.0, false, INK_SOFT);
            Some(painter.short_block(&self.sentence, style, widest, LINES)?)
        };
        // The same marker as on the word itself.
        let marks = match (&sentence, self.meaning_below()) {
            (Some(block), Some(place)) => {
                let count = |to: usize| self.sentence[..to].encode_utf16().count() as u32;
                let place = count(place.start)..count(place.end);
                block.areas(place).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        let note = block(&self.note, style(12.0, false, INK_SOFT))?;

        // The word stands above the red line of the card, and everything else below it.
        let below: Vec<(&Block, f32)> = [(&meaning, 0.0), (&sentence, 4.0), (&note, 8.0)]
            .into_iter()
            .filter_map(|(block, space)| Some((block.as_ref()?, space)))
            .collect();
        let head = word.as_ref().map_or(0.0, |word| word.height + 12.0);
        let height = head + below.iter().map(|(b, space)| b.height + space).sum::<f32>() + 18.0;
        let blocks = below.iter().map(|(block, _)| *block).chain(&word);
        let width = blocks.map(|b| b.width).fold(40.0, f32::max).min(widest) + EDGE * 2.0;

        let card = Rect::new(SHADOW, SHADOW, width, height);
        let dots = |length: f32| ((length + SHADOW * 2.0) * scale).ceil() as i32;
        Canvas::draw(painter, (dots(width), dots(height)), scale, |paper| {
            for i in 0..SHADOW as i32 {
                let area = card.grow(i as f32);
                paper.fill(area, CORNER + i as f32, Color(0, 0.028))?;
            }
            paper.fill(card, CORNER, CARD)?;
            paper.frame(card, CORNER, 1.0, INK.fade(0.25))?;
            let left = card.left + EDGE;
            if let Some(word) = &word {
                paper.write(word, left, card.top + 6.0)?;
                let line = Rect::new(card.left + 0.5, card.top + head - 2.0, width - 1.0, 1.5);
                paper.fill(line, 0.0, RULE)?;
            }
            let mut top = card.top + head + 8.0;
            for (block, space) in &below {
                if sentence.as_ref().is_some_and(|s| std::ptr::eq(s, *block)) {
                    for mark in &marks {
                        let area = mark.shift(left, top + space).grow(1.0);
                        paper.fill(area, 2.0, MARKER.fade(0.5))?;
                    }
                }
                paper.write(block, left, top + space)?;
                top += space + block.height;
            }
            Ok(())
        })
    }
}

/// Finds a place for the card, so that it covers neither what it is about nor the mouse.
fn place(size: (i32, i32), about: Area, screen: &Screen) -> (i32, i32) {
    let dots = |length: f32| (length * screen.scale) as i32;
    let (shadow, all) = (dots(SHADOW), screen.area);
    // The card grows while text arrives. It should not jump to the other side then, so this
    // does not depend on its size.
    let above = about.top - all.top;
    let below = all.bottom - about.bottom;
    let y = if above > dots(230.0) || above > below {
        about.top - dots(GAP) - size.1 + shadow
    } else {
        about.bottom + dots(POINTER) - shadow
    };
    let x = about.left - dots(EDGE) - shadow;
    let last = (all.right - size.0, all.bottom - size.1);
    (
        x.min(last.0).max(all.left),
        y.min(last.1 + shadow).max(all.top - shadow),
    )
}

/// The card on the screen, together with a marker on the word.
pub struct Bubble {
    painter: Painter,
    card: Layer,
    marker: Layer,
}

impl Bubble {
    pub fn new() -> Result<Bubble> {
        Ok(Bubble {
            painter: Painter::new()?,
            marker: Layer::new()?,
            card: Layer::new()?,
        })
    }

    pub fn painter(&self) -> &Painter {
        &self.painter
    }

    pub fn show(&self, card: &Card, about: Area, language: &str) -> Result<()> {
        let screen = Screen::at(about.center());
        let canvas = card.draw(&self.painter, language, screen.scale)?;
        let size = (canvas.width, canvas.height);
        self.card.show(&canvas, place(size, about, &screen))
    }

    /// Marks words on the screen, like with a highlighter.
    pub fn mark(&self, areas: &[Area]) -> Result<()> {
        let Some(all) = areas.iter().copied().reduce(|a, b| a.join(b)) else {
            self.marker.hide();
            return Ok(());
        };
        let scale = Screen::at(all.center()).scale;
        let size = (all.width().max(1), all.height().max(1));
        let canvas = Canvas::draw(&self.painter, size, scale, |paper| {
            for area in areas {
                let area = Rect::from_dots(area.shift(-all.left, -all.top), scale);
                paper.fill(area, 3.0, MARKER.fade(0.38))?;
            }
            Ok(())
        })?;
        self.marker.show(&canvas, (all.left, all.top))
    }

    pub fn hide(&self) {
        self.card.hide();
        self.marker.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meaning_is_found_in_the_sentence() {
        let find = |meaning: &str, sentence: &str| {
            let card = Card {
                meaning: meaning.to_owned(),
                sentence: sentence.to_owned(),
                ..Card::default()
            };
            card.meaning_below().map(|place| sentence[place].to_owned())
        };
        let found = find("推出", "我們的新計畫將在下週向所有客戶推出。");
        assert_eq!(found.as_deref(), Some("推出"));
        // One of several is enough, and capital letters do not matter.
        let found = find("Küste, ufer", "Sie sitzen am Ufer.");
        assert_eq!(found.as_deref(), Some("Ufer"));
        // Not in the middle of a word, and not a single letter that can stand for anything.
        assert_eq!(find("art", "The start was late."), None);
        assert_eq!(find("去", "他上個月去世了。"), None);
        assert_eq!(find("", "Nothing."), None);
    }

    #[test]
    fn the_card_covers_nothing_important() {
        let screen = Screen {
            area: Area::new(1920, 0, 1920, 1080),
            scale: 1.0,
        };
        let size = (300, 150);
        // Above the word, if there is space.
        let word = Area::new(2500, 500, 60, 24);
        let (x, y) = place(size, word, &screen);
        assert!(y + 150 - SHADOW as i32 <= 500 && x < 2500);
        // Below it at the top of the screen, and away from the right edge.
        let word = Area::new(3800, 20, 60, 24);
        let (x, y) = place(size, word, &screen);
        assert!(y + SHADOW as i32 > 44 && x + 300 <= 3840);
    }
}
