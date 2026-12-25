//! A part of the screen, and the text that has been found in it.

use crate::Result;
use crate::ocr::{Line, Ocr};
use crate::passage::{Passage, group};
use crate::picture::{Area, Picture};
use std::collections::HashMap;
use std::sync::Mutex;

/// Places are those on the screen.
pub struct Sight {
    pub area: Area,
    picture: Picture,
    /// The places of lines, sorted into passages.
    groups: Vec<Vec<Area>>,
    /// Reading takes much longer than finding, so lines are read only when they are needed.
    read: Mutex<HashMap<Area, Option<Line>>>,
}

impl Sight {
    /// Finds the text in a picture of `area`. Lines that look the same as `before` do not have to
    /// be read again. `scale` is the one of the screen.
    pub fn new(
        ocr: &Ocr,
        picture: Picture,
        area: Area,
        scale: f32,
        before: Option<&Sight>,
    ) -> Result<Sight> {
        // On dense screens, letters have more dots than it takes to find them.
        let found = if scale > 1.3 {
            let small = |side: usize| (side as f32 / scale).round().max(1.0) as usize;
            let small = picture.scale(small(picture.width), small(picture.height));
            let back = |side: i32| (side as f32 * scale).round() as i32;
            let found = ocr.find(&small)?.into_iter().map(|line| Area {
                left: back(line.left),
                top: back(line.top),
                right: back(line.right),
                bottom: back(line.bottom),
            });
            found.map(|line| line.cut_to(picture.area())).collect()
        } else {
            ocr.find(&picture)?
        };
        let lines: Vec<Area> = found.iter().map(|l| l.shift(area.left, area.top)).collect();
        let groups = group(&lines).into_iter();
        let mut sight = Sight {
            area,
            picture,
            groups: groups
                .map(|group| group.into_iter().map(|line| lines[line]).collect())
                .collect(),
            read: Mutex::default(),
        };
        if let Some(before) = before {
            let read = before.read.lock().unwrap();
            let same = read
                .iter()
                .filter(|(line, _)| lines.contains(line) && sight.shows_same(before, **line));
            sight.read = Mutex::new(same.map(|(line, read)| (*line, read.clone())).collect());
        }
        Ok(sight)
    }

    pub fn is_showing(&self, picture: &Picture, area: Area) -> bool {
        self.area == area && self.picture == *picture
    }

    fn shows_same(&self, other: &Sight, line: Area) -> bool {
        let part = |sight: &Sight| {
            let line = line.shift(-sight.area.left, -sight.area.top);
            let is_inside = line.cut_to(sight.picture.area()) == line;
            is_inside.then(|| sight.picture.cut(line))
        };
        part(self).is_some_and(|this| part(other).as_ref() == Some(&this))
    }

    /// The number of passages.
    pub fn count(&self) -> usize {
        self.groups.len()
    }

    /// The passage that is closest to a point, if it is not further away than `reach`.
    pub fn passage_at(&self, point: (i32, i32), reach: f32) -> Option<usize> {
        let distance = |i: usize| {
            let lines = self.groups[i].iter().map(|line| line.distance(point));
            lines.fold(f32::MAX, f32::min)
        };
        (0..self.groups.len())
            .map(|i| (i, distance(i)))
            .filter(|(_, distance)| *distance <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Whether any line of a passage reaches into an area.
    pub fn is_touching(&self, passage: usize, area: Area) -> bool {
        self.groups[passage].iter().any(|line| {
            let shared = line.cut_to(area);
            shared.width() > 0 && shared.height() > 0
        })
    }

    /// Reads a passage, or takes it from memory.
    pub fn read(&self, ocr: &Ocr, passage: usize) -> Result<Passage> {
        let mut lines = Vec::new();
        for &place in &self.groups[passage] {
            let known = self.read.lock().unwrap().get(&place).cloned();
            let line = match known {
                Some(line) => line,
                None => {
                    let (x, y) = (self.area.left, self.area.top);
                    let line = ocr.read(&self.picture, place.shift(-x, -y))?;
                    let line = line.map(|line| line.shift(x, y));
                    self.read.lock().unwrap().insert(place, line.clone());
                    line
                }
            };
            lines.extend(line);
        }
        Ok(Passage::new(lines))
    }

    /// The text of the passages that are closest to one, without that one itself. Stops after a
    /// few lines.
    pub fn nearby(&self, ocr: &Ocr, passage: usize) -> Result<String> {
        const LINES: usize = 6;
        let own = self.groups[passage]
            .iter()
            .copied()
            .reduce(|a, b| a.join(b));
        let center = own.unwrap_or_default().center();
        let distance = |i: usize| {
            let lines = self.groups[i].iter().map(|line| line.distance(center));
            lines.fold(f32::MAX, f32::min)
        };
        let mut others: Vec<usize> = (0..self.groups.len()).filter(|&i| i != passage).collect();
        others.sort_by(|&a, &b| distance(a).total_cmp(&distance(b)));
        let mut count = 0;
        others.retain(|&i| {
            count += self.groups[i].len();
            count <= LINES
        });
        // Back in the order in which they are on the screen.
        others.sort();
        let mut text = String::new();
        for i in others {
            text.push_str(&self.read(ocr, i)?.text());
            text.push('\n');
        }
        Ok(text.trim().to_owned())
    }
}
