//! Puts lines together to passages, and finds words and sentences in them.
//!
//! On a screen, a sentence is rarely in one piece. It goes on in the next line, a word can be
//! cut in two at the end of a line, and other text can stand right beside it.

use crate::ocr::Line;
use crate::picture::Area;
use icu_segmenter::WordSegmenter;
use std::ops::Range;

/// How long the part of a sentence that is worth translating should be, counted in letters. The
/// ones of languages without spaces say more, and count for three.
const LEAST: usize = 20;
const MOST: usize = 110;

/// A place in reading direction. This makes lines from top to bottom, which follow each other
/// from right to left, the same as all others.
#[derive(Clone, Copy)]
struct Place {
    start: i32,
    end: i32,
    top: i32,
    bottom: i32,
    vertical: bool,
}

impl Place {
    fn new(area: Area) -> Place {
        let vertical = is_vertical(area);
        let (start, end, top, bottom) = if vertical {
            (area.top, area.bottom, -area.right, -area.left)
        } else {
            (area.left, area.right, area.top, area.bottom)
        };
        Place {
            start,
            end,
            top,
            bottom,
            vertical,
        }
    }

    fn size(&self) -> i32 {
        self.bottom - self.top
    }

    fn is_like(&self, other: &Place) -> bool {
        let (small, big) = (self.size().min(other.size()), self.size().max(other.size()));
        self.vertical == other.vertical && big * 10 <= small * 15
    }

    /// Whether both are parts of the same line.
    fn is_beside(&self, other: &Place) -> bool {
        let size = self.size().max(other.size());
        let shared = self.bottom.min(other.bottom) - self.top.max(other.top);
        let gap = self.start.max(other.start) - self.end.min(other.end);
        self.is_like(other) && shared * 10 > size * 6 && gap < size
    }

    /// Whether one of them is the next line after the other.
    fn is_next(&self, other: &Place) -> bool {
        let size = self.size().min(other.size());
        let gap = self.top.max(other.top) - self.bottom.min(other.bottom);
        let shared = self.end.min(other.end) - self.start.max(other.start);
        let shorter = (self.end - self.start).min(other.end - other.start);
        // Frames around lines are generous and can overlap a little.
        self.is_like(other) && (-size / 2..size * 4 / 5).contains(&gap) && shared * 2 > shorter
    }
}

/// Whether text in this place is written from top to bottom.
pub fn is_vertical(area: Area) -> bool {
    area.height() * 2 > area.width() * 3
}

/// Sorts lines into passages. Gives the numbers of the lines, in the order to read them.
pub fn group(areas: &[Area]) -> Vec<Vec<usize>> {
    let places: Vec<Place> = areas.iter().map(|&area| Place::new(area)).collect();
    let mut left: Vec<usize> = (0..places.len()).collect();
    let mut passages = Vec::new();
    while let Some(first) = left.pop() {
        let mut passage = vec![first];
        let mut done = 0;
        while let Some(&line) = passage.get(done) {
            let place = places[line];
            left.retain(|&other| {
                let belongs = place.is_beside(&places[other]) || place.is_next(&places[other]);
                if belongs {
                    passage.push(other);
                }
                !belongs
            });
            done += 1;
        }
        sort(&mut passage, &places);
        passages.push(passage);
    }
    // From top to bottom, so that the result does not depend on the order before.
    passages.sort_by_key(|passage| (areas[passage[0]].top, areas[passage[0]].left));
    passages
}

/// Line by line, and parts of the same line one after the other.
fn sort(passage: &mut [usize], places: &[Place]) {
    passage.sort_by_key(|&line| places[line].top);
    let is_same_line = |a: &usize, b: &usize| {
        let (a, b) = (&places[*a], &places[*b]);
        let shared = a.bottom.min(b.bottom) - a.top.max(b.top);
        shared * 2 > a.size().min(b.size())
    };
    for row in passage.chunk_by_mut(is_same_line) {
        row.sort_by_key(|&line| places[line].start);
    }
}

/// Text that belongs together, and where on the screen each letter of it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Passage {
    pub lines: Vec<Line>,
    letters: Vec<Spot>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    letter: char,
    /// The number of the line, and of the letter in it. Spaces between lines have none.
    place: Option<(usize, usize)>,
}

impl Passage {
    /// The lines have to be in the right order.
    pub fn new(lines: Vec<Line>) -> Passage {
        let mut passage = Passage::default();
        for line in lines {
            passage.add(line);
        }
        passage
    }

    fn add(&mut self, line: Line) {
        let first = line.letters.first().map(|l| l.letter);
        let last = self.letters.last().map(|spot| spot.letter);
        if let (Some(first), Some(last)) = (first, last) {
            let before = self.letters.iter().rev().nth(1).map(|spot| spot.letter);
            let is_cut = matches!(last, '-' | '\u{2010}' | '\u{AD}')
                && before.is_some_and(char::is_alphabetic)
                && first.is_lowercase();
            if is_cut {
                self.letters.pop();
            } else if !(is_dense(first) || is_dense(last)) {
                let (letter, place) = (' ', None);
                self.letters.push(Spot { letter, place });
            }
        }
        let number = self.lines.len();
        self.letters
            .extend(line.letters.iter().enumerate().map(|(i, letter)| Spot {
                letter: letter.letter,
                place: Some((number, i)),
            }));
        self.lines.push(line);
    }

    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }

    pub fn text(&self) -> String {
        self.part(0..self.letters.len())
    }

    /// Ranges count letters.
    pub fn part(&self, range: Range<usize>) -> String {
        self.letters[range].iter().map(|s| s.letter).collect()
    }

    /// The same range, counted in bytes of the text.
    pub fn bytes(&self, range: &Range<usize>) -> Range<usize> {
        let count = |to: usize| self.letters[..to].iter().map(|s| s.letter.len_utf8()).sum();
        count(range.start)..count(range.end)
    }

    /// The word at a point on the screen, or right beside it.
    pub fn word_at(&self, point: (i32, i32)) -> Option<Range<usize>> {
        let line = (0..self.lines.len()).min_by(|&a, &b| {
            let distance = |i: usize| self.lines[i].area.distance(point);
            distance(a).total_cmp(&distance(b))
        })?;
        let position = if self.lines[line].vertical {
            point.1
        } else {
            point.0
        } as f32;
        // The closest letter that can be a part of a word.
        let letters = self.letters.iter().enumerate();
        let (index, _) = letters
            .filter(|(_, spot)| spot.letter.is_alphanumeric())
            .filter_map(|(i, spot)| {
                let (number, letter) = spot.place?;
                let letter = self.lines[number].letters[letter];
                let distance = (letter.from - position).max(position - letter.to).max(0.0);
                (number == line).then_some((i, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(self.word_around(index))
    }

    fn word_around(&self, index: usize) -> Range<usize> {
        // Knows the rules of most languages, and has a dictionary for those without spaces.
        let segmenter = WordSegmenter::new_auto(Default::default());
        let text = self.text();
        // It counts in bytes.
        let start = self.bytes(&(index..index + 1)).start;
        let breaks: Vec<usize> = segmenter.segment_str(&text).collect();
        let next = breaks.partition_point(|&place| place <= start);
        let count = |bytes: usize| text[..bytes].chars().count();
        let end = breaks
            .get(next)
            .map_or(self.letters.len(), |&place| count(place));
        self.with_hyphens(count(breaks[next - 1])..end)
    }

    /// Words such as "well-known" mean something only as a whole.
    fn with_hyphens(&self, mut word: Range<usize>) -> Range<usize> {
        let is_hyphen = |i: usize| self.letters.get(i).is_some_and(|s| s.letter == '-');
        let is_letter = |i: usize| {
            let letter = self.letters.get(i).map(|s| s.letter);
            letter.is_some_and(|l| l.is_alphabetic() && !is_dense(l))
        };
        while is_hyphen(word.end) && is_letter(word.end + 1) && is_letter(word.end - 1) {
            word.end += 1;
            while is_letter(word.end) {
                word.end += 1;
            }
        }
        while word.start > 1
            && is_hyphen(word.start - 1)
            && is_letter(word.start - 2)
            && is_letter(word.start)
        {
            word.start -= 1;
            while word.start > 0 && is_letter(word.start - 1) {
                word.start -= 1;
            }
        }
        word
    }

    /// The sentence that a word is in.
    pub fn sentence_around(&self, word: &Range<usize>) -> Range<usize> {
        let ends = |i: usize| self.ends_sentence(i);
        let mut start = (0..word.start)
            .rev()
            .find(|&i| ends(i))
            .map_or(0, |i| i + 1);
        while start < word.start && self.letters[start].letter.is_whitespace() {
            start += 1;
        }
        let end = (word.end..self.letters.len()).find(|&i| ends(i));
        start..end.map_or(self.letters.len(), |i| i + 1)
    }

    /// The part of a sentence around a word, such as up to the next comma. Sentences can be long,
    /// and most of a long one does not matter for the word.
    pub fn part_around(&self, word: &Range<usize>, sentence: &Range<usize>) -> Range<usize> {
        let length = |range: Range<usize>| -> usize {
            let letters = self.letters[range].iter();
            letters
                .map(|s| if is_dense(s.letter) { 3 } else { 1 })
                .sum()
        };
        let mut cuts = vec![sentence.start];
        cuts.extend(
            (sentence.start..sentence.end - 1)
                .filter(|&i| self.is_cut(i))
                .map(|i| i + 1),
        );
        cuts.push(sentence.end);
        let mut first = cuts.partition_point(|&cut| cut <= word.start) - 1;
        let mut last = cuts.partition_point(|&cut| cut < word.end);
        while length(cuts[first]..cuts[last]) < LEAST && last - first < cuts.len() - 1 {
            if last < cuts.len() - 1 {
                last += 1;
            } else {
                first -= 1;
            }
        }

        let all = cuts[first]..cuts[last];
        let (mut start, mut end) = (word.start, word.end);
        while length(start..end) < MOST && (start > all.start || end < all.end) {
            start = start.saturating_sub(1).max(all.start);
            end = (end + 1).min(all.end);
        }
        let letter = |i: usize| self.letters[i].letter;
        // Only whole words.
        let is_inside = |i: usize| belong_together(letter(i - 1), letter(i));
        while start > all.start && start < word.start && is_inside(start) {
            start += 1;
        }
        while end < all.end && end > word.end && is_inside(end) {
            end -= 1;
        }
        // Nothing that only stands between two parts.
        let is_between = |i: usize| letter(i).is_whitespace() || is_separator(letter(i));
        while start < word.start && is_between(start) {
            start += 1;
        }
        while end > word.end && is_between(end - 1) {
            end -= 1;
        }
        start..end
    }

    /// Whether a new part of a sentence begins after this letter.
    fn is_cut(&self, index: usize) -> bool {
        let letter = |i: usize| self.letters.get(i).map(|spot| spot.letter);
        let (before, this, after) = (
            index.checked_sub(1).and_then(letter),
            self.letters[index].letter,
            letter(index + 1),
        );
        let is_free = after.is_none_or(|c| c.is_whitespace() || is_dense(c));
        match this {
            '，' | '、' | '；' | '：' | '）' | '—' => true,
            // Not in "1,000" and "10:30".
            ',' | ';' | ':' | ')' => is_free,
            '"' | '\u{201D}' | '\'' | '\u{2019}' => is_free && before == Some(','),
            '-' | '–' | '|' | '•' | '·' => is_free && before.is_none_or(char::is_whitespace),
            _ => matches!(after, Some('(' | '（')) || this.is_whitespace() && self.is_gap(index),
        }
    }

    /// Whether a space is so wide that different things stand on both sides, as in a menu.
    fn is_gap(&self, space: usize) -> bool {
        let place = |i: usize| self.letters.get(i).and_then(|spot| spot.place);
        let before = space.checked_sub(1).and_then(place);
        let (Some((line, a)), Some((next, b))) = (before, place(space + 1)) else {
            return false;
        };
        let letters = &self.lines[line].letters;
        let area = self.lines[line].area;
        let size = area.width().min(area.height()) as f32;
        line == next && letters[b].from - letters[a].to > size * 1.2
    }

    /// Whether a sentence is complete, or goes on somewhere else.
    pub fn is_finished(&self, sentence: &Range<usize>) -> bool {
        sentence.end > 0 && self.ends_sentence(sentence.end - 1)
    }

    /// Whether a sentence ends with this letter, including closing quotation marks.
    fn ends_sentence(&self, index: usize) -> bool {
        let letter = |i: usize| self.letters.get(i).map(|spot| spot.letter);
        let is_closing = |c: char| {
            matches!(
                c,
                '"' | '\'' | ')' | '\u{201D}' | '\u{2019}' | '」' | '』' | '）'
            )
        };
        if letter(index + 1).is_some_and(|c| is_closing(c) || is_stop(c)) {
            return false;
        }
        let mut last = index;
        while letter(last).is_some_and(is_closing) && last > 0 {
            last -= 1;
        }
        // As in: "Is it?" he asked.
        let is_followed_by_new = letter(index + 1).is_none_or(char::is_whitespace)
            && !letter(index + 2).is_some_and(char::is_lowercase);
        match letter(last) {
            Some('。' | '！' | '？' | '｡' | '।' | '؟') => true,
            Some('!' | '?' | '\u{2026}') => is_followed_by_new,
            Some('.') => {
                let mut start = last;
                while start > 0 && letter(start - 1).is_some_and(char::is_alphanumeric) {
                    start -= 1;
                }
                let before = self.part(start..last);
                const SHORT: [&str; 12] = [
                    "Mr", "Mrs", "Ms", "Dr", "Prof", "St", "vs", "etc", "No", "Fig", "approx", "Jr",
                ];
                let is_short = SHORT.contains(&before.as_str())
                    || before.chars().count() == 1 && before.chars().all(char::is_alphabetic);
                is_followed_by_new && !is_short
            }
            _ => false,
        }
    }

    /// Where some of the letters are on the screen, one area for each line.
    pub fn areas(&self, range: Range<usize>) -> Vec<Area> {
        let places: Vec<(usize, usize)> =
            self.letters[range].iter().filter_map(|s| s.place).collect();
        places
            .chunk_by(|a, b| a.0 == b.0)
            .map(|part| self.lines[part[0].0].area_of(part[0].1..part[part.len() - 1].1 + 1))
            .collect()
    }

    pub fn all_areas(&self) -> Vec<Area> {
        self.areas(0..self.letters.len())
    }

    /// Only the words that are at least halfway inside the area.
    pub fn inside(&self, area: Area) -> Passage {
        let mut lines = Vec::new();
        for line in &self.lines {
            let mut kept = Vec::new();
            for word in line
                .letters
                .chunk_by(|a, b| belong_together(a.letter, b.letter))
            {
                let middle = (word[0].from + word[word.len() - 1].to) as i32 / 2;
                let (x, y) = line.area.center();
                let center = if line.vertical {
                    (x, middle)
                } else {
                    (middle, y)
                };
                if area.contains(center) {
                    kept.extend_from_slice(word);
                }
            }
            while kept.last().is_some_and(|l| l.letter.is_whitespace()) {
                kept.pop();
            }
            let spaces = kept.iter().take_while(|l| l.letter.is_whitespace()).count();
            kept.drain(..spaces);
            if !kept.is_empty() {
                let mut line = Line {
                    letters: kept,
                    ..line.clone()
                };
                line.area = line.area_of(0..line.letters.len());
                lines.push(line);
            }
        }
        Passage::new(lines)
    }
}

fn belong_together(a: char, b: char) -> bool {
    !(a.is_whitespace() || b.is_whitespace() || is_dense(a) || is_dense(b))
}

/// What stands between the parts of a sentence.
fn is_separator(c: char) -> bool {
    matches!(
        c,
        ',' | ';'
            | ':'
            | '，'
            | '、'
            | '；'
            | '：'
            | '-'
            | '–'
            | '—'
            | '|'
            | '•'
            | '·'
            | '('
            | '（'
    )
}

fn is_stop(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '\u{2026}' | '。' | '！' | '？')
}

/// Letters that are written without spaces between words.
pub fn is_dense(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0EFF}'
        | '\u{3000}'..='\u{30FF}'
        | '\u{3400}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FF00}'..='\u{FFEF}'
    )
}

/// Joins pieces that were chosen one after the other. A sentence that stops in the middle goes
/// on in the next piece.
pub fn join(pieces: &[Passage]) -> String {
    let mut text = String::new();
    for piece in pieces.iter().filter(|piece| !piece.is_empty()) {
        if !text.is_empty() {
            let ends =
                text.trim_end_matches(['"', '\'', ')', '\u{201D}', '\u{2019}', '」', '』', '）']);
            let dense = ends.chars().next_back().is_some_and(is_dense);
            if ends.ends_with(is_stop) {
                text.push('\n');
            } else if !dense {
                text.push(' ');
            }
        }
        text.push_str(&piece.text());
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::Letter;

    /// A line in which every letter is 10 wide and 20 high.
    fn line(left: i32, top: i32, text: &str) -> Line {
        let letters: Vec<Letter> = text
            .chars()
            .enumerate()
            .map(|(i, letter)| Letter {
                letter,
                from: (left + i as i32 * 10) as f32,
                to: (left + i as i32 * 10 + 10) as f32,
            })
            .collect();
        Line {
            area: Area::new(left, top, letters.len() as i32 * 10, 20),
            letters,
            vertical: false,
        }
    }

    fn passage(lines: &[&str]) -> Passage {
        let lines = lines.iter().enumerate();
        Passage::new(
            lines
                .map(|(i, text)| line(0, i as i32 * 25, text))
                .collect(),
        )
    }

    fn word(passage: &Passage, x: i32, y: i32) -> String {
        passage.part(passage.word_at((x, y)).unwrap())
    }

    #[test]
    fn columns_stay_apart() {
        let areas = [
            Area::new(500, 0, 300, 20),
            Area::new(0, 25, 280, 20),
            Area::new(0, 0, 300, 20),
            Area::new(500, 25, 100, 20),
            // A new paragraph, and a heading.
            Area::new(0, 80, 300, 20),
            Area::new(0, -50, 400, 45),
        ];
        let groups = group(&areas);
        assert_eq!(groups, [vec![5], vec![2, 1], vec![0, 3], vec![4]]);
    }

    #[test]
    fn a_line_in_two_parts_is_one_line() {
        let areas = [
            Area::new(110, 1, 100, 20),
            Area::new(0, 0, 100, 20),
            Area::new(0, 26, 200, 20),
        ];
        assert_eq!(group(&areas), [vec![1, 0, 2]]);
    }

    #[test]
    fn vertical_lines_are_read_from_the_right() {
        let areas = [
            Area::new(0, 0, 30, 150),
            Area::new(80, 0, 30, 200),
            Area::new(40, 0, 30, 220),
        ];
        assert_eq!(group(&areas), [vec![1, 2, 0]]);
    }

    #[test]
    fn lines_are_joined() {
        assert_eq!(passage(&["He gave", "it up."]).text(), "He gave it up.");
        assert_eq!(passage(&["a trans-", "lation"]).text(), "a translation");
        assert_eq!(passage(&["1990-", "2000"]).text(), "1990- 2000");
        assert_eq!(passage(&["彼は最後", "まで"]).text(), "彼は最後まで");
    }

    #[test]
    fn words_are_found() {
        let text = passage(&["Don't trans-", "late a well-known word."]);
        assert_eq!(word(&text, 25, 10), "Don't");
        // Both halves are the same word.
        assert_eq!(word(&text, 80, 10), "translate");
        assert_eq!(word(&text, 15, 35), "translate");
        assert_eq!(word(&text, 120, 35), "well-known");
        // On the full stop, and outside of the line.
        assert_eq!(word(&text, 225, 35), "word");
        assert_eq!(word(&text, 400, 35), "word");
        let areas = text.areas(text.word_at((80, 10)).unwrap());
        assert_eq!(areas, [Area::new(60, 0, 50, 20), Area::new(0, 25, 40, 20)]);
    }

    #[test]
    fn words_without_spaces_are_found() {
        let text = passage(&["彼は夢を追いかけ続けた。"]);
        assert_eq!(word(&text, 5, 10), "彼");
        assert_eq!(word(&text, 25, 10), "夢");
        let text = passage(&["私は図書館で勉強します"]);
        assert_eq!(word(&text, 35, 10), "図書館");
    }

    #[test]
    fn sentences_are_found() {
        let text = passage(&[
            "It is 3.5 m, says Mr. Smith.",
            "\"Is it?\" he asked. No",
            "way!",
        ]);
        let sentence = |x, y| {
            let word = text.word_at((x, y)).unwrap();
            text.part(text.sentence_around(&word))
        };
        assert_eq!(sentence(5, 10), "It is 3.5 m, says Mr. Smith.");
        assert_eq!(sentence(120, 35), "\"Is it?\" he asked.");
        assert_eq!(sentence(5, 60), "No way!");
        let text = passage(&["It ends. This does"]);
        let all = 0..text.text().len();
        assert!(!text.is_finished(&text.sentence_around(&all)));
        assert!(text.is_finished(&text.sentence_around(&(0..2))));
    }

    #[test]
    fn a_box_takes_the_words_inside() {
        let text = passage(&["one two three", "four five six"]);
        // It ends in the middle of "three" and at the start of "six".
        let part = text.inside(Area::new(40, 0, 70, 60));
        assert_eq!(part.text(), "two three five");
        assert!(text.inside(Area::new(500, 0, 50, 50)).is_empty());
    }

    #[test]
    fn only_the_part_around_a_word_matters() {
        let part = |text: &str, word: &str| {
            let passage = passage(&[text]);
            let start = text[..text.find(word).unwrap()].chars().count();
            let word = start..start + word.chars().count();
            let sentence = passage.sentence_around(&word);
            passage.part(passage.part_around(&word, &sentence))
        };
        let text = "If you want to be safe, turn on the second lock, and never open links.";
        assert_eq!(part(text, "turn"), "turn on the second lock");
        assert_eq!(part(text, "links"), "and never open links.");
        // Very short parts say too little, so they get the next one or the one before.
        let text = "However, it costs 1,000 euros (a lot), I think.";
        assert_eq!(part(text, "However"), "However, it costs 1,000 euros");
        assert_eq!(
            part(text, "think"),
            "it costs 1,000 euros (a lot), I think."
        );
        let text = "結局、部長が首を縦に振らなかったため、決定は来月まで持ち越された。";
        assert_eq!(part(text, "首"), "部長が首を縦に振らなかったため");
        assert_eq!(part(text, "結局"), "結局、部長が首を縦に振らなかったため");
        // Without any commas, only so many words on both sides.
        let text = "word ".repeat(60) + "middle" + &" word".repeat(60);
        let short = part(&text, "middle");
        assert!(short.starts_with("word ") && short.ends_with(" word"));
        assert!((90..=MOST).contains(&short.len()), "{}", short.len());
        assert_eq!(part("It is short.", "short"), "It is short.");
    }

    #[test]
    fn pieces_become_one_text() {
        let pieces = [
            passage(&["The wall was"]),
            passage(&["built to last."]),
            passage(&["Nobody cared."]),
        ];
        assert_eq!(join(&pieces), "The wall was built to last.\nNobody cared.");
        let pieces = [passage(&["それでも俺は"]), passage(&["行くしかない"])];
        assert_eq!(join(&pieces), "それでも俺は行くしかない");
    }
}
