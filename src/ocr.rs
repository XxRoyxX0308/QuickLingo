//! Finds text in a picture and reads it, with the free models of PP-OCR.
//!
//! One model marks where text is. Another one reads a single line of it, and also tells where in
//! the line it saw every letter. That is enough to know which word the mouse points at.

use crate::Result;
use crate::picture::{Area, Picture};
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use std::path::Path;

/// A line of text, or what looks like one, such as a line in one of several columns.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub area: Area,
    pub letters: Vec<Letter>,
    /// Whether it is written from top to bottom.
    pub vertical: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letter {
    pub letter: char,
    /// The part of the line that belongs to it: from left to right, or from top to bottom.
    pub from: f32,
    pub to: f32,
}

impl Line {
    pub fn text(&self) -> String {
        self.letters.iter().map(|l| l.letter).collect()
    }

    /// Moves it to another place.
    pub fn shift(mut self, x: i32, y: i32) -> Line {
        let along = if self.vertical { y } else { x } as f32;
        for letter in &mut self.letters {
            letter.from += along;
            letter.to += along;
        }
        self.area = self.area.shift(x, y);
        self
    }

    /// The place of some of its letters.
    pub fn area_of(&self, letters: std::ops::Range<usize>) -> Area {
        let letters = &self.letters[letters];
        let (Some(first), Some(last)) = (letters.first(), letters.last()) else {
            return self.area;
        };
        let mut area = self.area;
        if self.vertical {
            (area.top, area.bottom) = (first.from as i32, last.to.ceil() as i32);
        } else {
            (area.left, area.right) = (first.from as i32, last.to.ceil() as i32);
        }
        area
    }
}

pub struct Ocr {
    finder: Model,
    readers: Vec<Reader>,
}

struct Reader {
    model: Model,
    letters: Vec<char>,
}

/// Names of the model files.
pub const FINDER: &str = "find.onnx";
/// The first one knows English, Chinese, Japanese and most languages with Latin letters. The
/// others are asked when it is not sure.
pub const READERS: [(&str, &str); 3] = [
    ("read.onnx", include_str!("../assets/letters.txt")),
    (
        "read-korean.onnx",
        include_str!("../assets/letters-korean.txt"),
    ),
    (
        "read-cyrillic.onnx",
        include_str!("../assets/letters-cyrillic.txt"),
    ),
];

/// How sure the finder has to be about a dot, and about a whole line.
const DOT: f32 = 0.2;
const LINE: f32 = 0.45;
/// The finder marks only the middle of lines. This is how much they grow afterwards.
const GROW: f32 = 1.4;
/// The reader wants lines of this height.
const HEIGHT: usize = 48;
/// Below this, the other readers are asked too.
const SURE: f32 = 0.85;
/// Below this, it is no text at all, but a pattern that looks a bit like it.
const NONSENSE: f32 = 0.5;

impl Ocr {
    pub fn load(folder: &Path) -> Result<Ocr> {
        let load = |name: &str| {
            Model::load_file(folder.join(name))
                .map_err(|error| format!("Could not load the text reader: {error}"))
        };
        let readers = READERS.iter().map(|(name, letters)| {
            Ok(Reader {
                model: load(name)?,
                letters: letters.lines().filter_map(|l| l.chars().next()).collect(),
            })
        });
        Ok(Ocr {
            finder: load(FINDER)?,
            readers: readers.collect::<Result<_>>()?,
        })
    }

    /// Finds the places of all lines, in no particular order.
    pub fn find(&self, picture: &Picture) -> Result<Vec<Area>> {
        // The model wants multiples of 32. The rest is filled up with the color of the edge.
        let [width, height] = [picture.width, picture.height].map(|side| side.next_multiple_of(32));
        const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
        const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];
        let mut input = Vec::with_capacity(width * height * 3);
        for channel in 0..3 {
            for y in 0..height {
                let row = picture.row(y.min(picture.height - 1));
                let value =
                    |dot: &[u8; 4]| (dot[channel] as f32 / 255.0 - MEAN[channel]) / SPREAD[channel];
                input.extend(row.iter().map(value));
                let last = input[input.len() - 1];
                input.extend(std::iter::repeat_n(last, width - picture.width));
            }
        }
        let input = NdTensor::from_data([1, 3, height, width], input);
        let marks: NdTensor<f32, 4> = run(&self.finder, input)?;
        let marks = marks.to_vec();
        Ok(outline(&marks, width, height)
            .into_iter()
            .map(|area| area.cut_to(picture.area()))
            .filter(|area| area.width() > 3 && area.height() > 3)
            .collect())
    }

    /// Reads one line. Returns `None` if there is nothing that makes sense.
    pub fn read(&self, picture: &Picture, area: Area) -> Result<Option<Line>> {
        let vertical = area.height() * 2 > area.width() * 3;
        let mut strip = picture.cut(area);
        if vertical {
            strip = strip.turn_left();
        }
        let input = strip_input(&strip);
        // A reader leaves out letters that it does not know, and is sure about the rest. Even
        // wide letters fill the line if there are about as many as this.
        let expected = strip.width as f32 / strip.height as f32 * 0.5;
        let mut best = (0.0, Vec::new());
        for reader in &self.readers {
            let (sure, letters) = reader.read(input.clone())?;
            let sure_of_all = sure * (letters.len() as f32 / expected).min(1.0);
            if sure > NONSENSE && sure_of_all > best.0 {
                best = (sure_of_all, letters);
            }
            if best.0 > SURE {
                break;
            }
        }
        let (start, length) = if vertical {
            (area.top as f32, area.height() as f32)
        } else {
            (area.left as f32, area.width() as f32)
        };
        let letters: Vec<Letter> = share_out(&best.1)
            .into_iter()
            .map(|(letter, from, to)| Letter {
                letter,
                from: start + from * length,
                to: start + to * length,
            })
            .collect();
        Ok((!letters.is_empty()).then_some(Line {
            area,
            letters,
            vertical,
        }))
    }
}

fn run<const N: usize>(model: &Model, input: NdTensor<f32, 4>) -> Result<NdTensor<f32, N>> {
    let output = model.run_one(input.into(), None);
    let output = output.map_err(|error| format!("Could not read the text: {error}"))?;
    let output = output.try_into();
    output.map_err(|error| format!("Could not read the text: {error}"))
}

/// Puts a frame around every group of marked dots that touch each other.
fn outline(marks: &[f32], width: usize, height: usize) -> Vec<Area> {
    let mut seen = vec![false; marks.len()];
    let mut areas = Vec::new();
    let mut open = Vec::new();
    for start in 0..marks.len() {
        if seen[start] || marks[start] <= DOT {
            continue;
        }
        seen[start] = true;
        open.push(start);
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        let (mut sum, mut count) = (0.0, 0);
        while let Some(dot) = open.pop() {
            let (x, y) = (dot % width, dot / width);
            (left, right) = (left.min(x), right.max(x + 1));
            (top, bottom) = (top.min(y), bottom.max(y + 1));
            sum += marks[dot];
            count += 1;
            for y in y.saturating_sub(1)..(y + 2).min(height) {
                for x in x.saturating_sub(1)..(x + 2).min(width) {
                    let next = y * width + x;
                    if !seen[next] && marks[next] > DOT {
                        seen[next] = true;
                        open.push(next);
                    }
                }
            }
        }
        let (w, h) = ((right - left) as f32, (bottom - top) as f32);
        if w.min(h) < 3.0 || sum / (count as f32) < LINE {
            continue;
        }
        let grow = (w * h * GROW / (2.0 * (w + h))).round() as i32;
        areas.push(Area {
            left: left as i32 - grow,
            top: top as i32 - grow,
            right: right as i32 + grow,
            bottom: bottom as i32 + grow,
        });
    }
    areas
}

/// Scales a line to the height that the reader wants.
fn strip_input(strip: &Picture) -> NdTensor<f32, 4> {
    let width = (strip.width * HEIGHT).div_ceil(strip.height).max(16);
    let strip = strip.scale(width, HEIGHT);
    let mut input = Vec::with_capacity(width * HEIGHT * 3);
    for channel in 0..3 {
        let value = |dot: &[u8; 4]| dot[channel] as f32 / 127.5 - 1.0;
        input.extend(strip.dots.iter().map(value));
    }
    NdTensor::from_data([1, 3, HEIGHT, width], input)
}

/// A letter, and where in the line it was seen, from 0 to 1.
type Seen = (char, f32);

impl Reader {
    /// Also returns how sure the model is, from 0 to 1.
    fn read(&self, input: NdTensor<f32, 4>) -> Result<(f32, Vec<Seen>)> {
        // For every step from left to right, how likely each letter is. Number 0 stands for
        // "nothing new", and the one after all others for a space.
        let output: NdTensor<f32, 3> = run(&self.model, input)?;
        let [_, steps, kinds] = output.shape();
        let output = output.to_vec();
        let mut letters = Vec::new();
        let (mut sum, mut previous) = (0.0, 0);
        for (step, chances) in output.chunks_exact(kinds).enumerate() {
            let best = chances.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1));
            let (kind, chance) = best.map_or((0, 0.0), |(kind, chance)| (kind, *chance));
            if kind != 0 && kind != previous {
                let letter = self.letters.get(kind - 1).copied().unwrap_or(' ');
                letters.push((letter, (step as f32 + 0.5) / steps as f32));
                sum += chance;
            }
            previous = kind;
        }
        let sure = sum / letters.len().max(1) as f32;
        while letters.last().is_some_and(|l| l.0 == ' ') {
            letters.pop();
        }
        let spaces = letters.iter().take_while(|l| l.0 == ' ').count();
        letters.drain(..spaces);
        Ok((sure, letters))
    }
}

/// Divides the line between its letters, halfway between those next to each other.
fn share_out(letters: &[Seen]) -> Vec<(char, f32, f32)> {
    let between = |i: usize| (letters[i].1 + letters[i + 1].1) / 2.0;
    (0..letters.len())
        .map(|i| {
            let from = if i == 0 { 0.0 } else { between(i - 1) };
            let to = if i + 1 == letters.len() {
                1.0
            } else {
                between(i)
            };
            (letters[i].0, from, to)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_of_dots_becomes_a_line() {
        let (width, height) = (64, 32);
        let mut marks = vec![0.0; width * height];
        for y in 10..14 {
            marks[y * width + 5..y * width + 25].fill(0.9);
            // Far too unsure.
            marks[y * width + 40..y * width + 60].fill(0.3);
        }
        let areas = outline(&marks, width, height);
        assert_eq!(areas.len(), 1);
        // 20 x 4 dots grow by 80 * 1.4 / 48, which is about 2.
        let expected = Area {
            left: 3,
            top: 8,
            right: 27,
            bottom: 16,
        };
        assert_eq!(areas[0], expected);
    }

    #[test]
    fn letters_share_the_line() {
        let shared = share_out(&[('a', 0.2), ('b', 0.4), ('c', 0.8)]);
        assert_eq!(shared[0], ('a', 0.0, 0.3));
        assert_eq!(shared[2].2, 1.0);
        assert!((shared[1].2 - 0.6).abs() < 1e-6);
    }
}
