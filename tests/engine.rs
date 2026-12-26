//! Reads and translates pictures with text that is known. This needs everything that QuickLingo
//! downloads, in its usual folder, and so it only runs when asked for:
//!
//!     cargo test --release --test engine -- --ignored --nocapture

mod common;

use quicklingo::lang::Language;
use quicklingo::look::{Found, find};
use quicklingo::model::Model;
use quicklingo::paint::{CARD, Canvas, Color, INK, Painter, Rect, Style};
use quicklingo::passage::join;
use quicklingo::pick::{Piece, read};
use quicklingo::picture::{Area, Picture};
use quicklingo::sight::Sight;
use quicklingo::tools::{Tools, default_folder};
use quicklingo::translator::{PROGRAM, Stop, Translator};
use std::sync::{Arc, LazyLock};
use std::time::Instant;

static TO: LazyLock<Language> = LazyLock::new(|| "zh-TW".to_owned().into());

static TOOLS: LazyLock<Tools> = LazyLock::new(|| {
    let folder = default_folder().unwrap();
    let translator = Arc::new(Translator::new(folder.clone(), Model::Best));
    let tools = Tools::load(&folder, translator).unwrap();
    let start = Instant::now();
    tools.translator.start("zh-TW".to_owned().into()).unwrap();
    println!("the translator was ready after {:?}", start.elapsed());
    tools
});

#[test]
#[ignore = "needs the download"]
fn moving_on_to_the_next_word_is_fast() {
    let translator = &TOOLS.translator;
    let mut slowest = std::time::Duration::ZERO;
    for (place, word) in RIVER.match_indices(' ').map(|(i, _)| i + 1).zip(1..12) {
        let end = place + RIVER[place..].find(' ').unwrap();
        let (stop, start) = (Stop::default(), Instant::now());
        let meaning = translator
            .explain(RIVER, place..end, "", *TO, &stop, |_| ())
            .unwrap();
        slowest = slowest.max(start.elapsed());
        println!(
            "{word}: {} = {meaning}, after {:?}",
            &RIVER[place..end],
            start.elapsed()
        );
        // The mouse moves on while the sentence is still being translated.
        let text = format!("{word}. {RIVER}");
        translator
            .translate(&text, "", *TO, &stop, |_| stop.stop())
            .unwrap();
    }
    assert!(slowest.as_millis() < 1000, "{slowest:?}");
}

/// Windows shows a message of its own for this, and the program waits until it is closed. That must
/// not happen.
#[test]
#[ignore = "needs the download"]
fn a_missing_library_is_explained() {
    let folder = std::env::temp_dir().join(format!("quicklingo-library-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let program = default_folder().unwrap().join(PROGRAM);
    std::fs::copy(program, folder.join(PROGRAM)).unwrap();
    let start = Instant::now();
    let error = Translator::new(folder.clone(), Model::Best)
        .start(*TO)
        .unwrap_err();
    assert!(error.contains("missing"), "{error}");
    assert!(start.elapsed().as_secs() < 10);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Text at a place, with a size and the width at which lines are broken.
type Text<'a> = (&'a str, (f32, f32), f32, f32);

/// Draws text on a screen of 1920 x 1080, times `scale`.
fn screen(name: &str, texts: &[Text], (paper, ink): (Color, Color), scale: f32) -> Sight {
    let painter = Painter::new().unwrap();
    let size = ((1920.0 * scale) as i32, (1080.0 * scale) as i32);
    let canvas = Canvas::draw(&painter, size, scale, |to| {
        to.fill(Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, paper)?;
        for &(text, (x, y), size, width) in texts {
            let style = Style {
                size,
                bold: false,
                color: ink,
                language: "ja",
            };
            to.write(&painter.block(text, style, width)?, x, y)?;
        }
        Ok(())
    });
    let picture = canvas.unwrap().picture();
    common::save(name, &picture);
    sight(picture, scale)
}

fn sight(picture: Picture, scale: f32) -> Sight {
    let area = picture.area();
    let start = Instant::now();
    let sight = Sight::new(&TOOLS.ocr, picture, area, scale, None).unwrap();
    println!("found {} passages in {:?}", sight.count(), start.elapsed());
    sight
}

fn look(sight: &Sight, point: (i32, i32), scale: f32) -> Found {
    let start = Instant::now();
    let found = find(&TOOLS, sight, point, scale).unwrap();
    let found = found.expect("there is a word");
    println!("read {:?} in {:?}", found.word, start.elapsed());
    found
}

/// What a word means, and the translation of its sentence.
fn explain(found: &Found) -> (String, String) {
    let (start, stop, mut first) = (Instant::now(), Stop::default(), None);
    let translator = &TOOLS.translator;
    let (text, place) = (&found.text, found.place.clone());
    let meaning = translator.explain(text, place, &found.nearby, *TO, &stop, |_| {
        first.get_or_insert(start.elapsed());
    });
    let (meaning, done) = (meaning.unwrap(), start.elapsed());
    let sentence = translator.translate(&found.sentence, text, *TO, &stop, |_| ());
    let sentence = sentence.unwrap();
    println!("  {} = {meaning}, after {first:?} and {done:?}", found.word);
    println!(
        "  {} = {sentence}, after {:?}",
        found.sentence,
        start.elapsed()
    );
    (meaning, sentence)
}

fn has_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

const WHITE: (Color, Color) = (CARD, INK);
const BLACK: (Color, Color) = (Color(0x101010, 1.0), Color(0xF0F0F0, 1.0));
const RIVER: &str = "The river had been rising for days when the engineers walked down to the bank \
                     and saw how much of it had gone. She keeps her savings in a small bank.";

#[test]
#[ignore = "needs the download"]
fn the_same_word_has_different_meanings() {
    let sight = screen(
        "engine-river",
        &[(RIVER, (100.0, 100.0), 16.0, 420.0)],
        WHITE,
        1.0,
    );
    let passage = &read(&TOOLS, &sight, Piece::Point((110, 110)), 1.0).unwrap()[0];
    // The lines are broken in the middle of the sentences.
    assert_eq!(passage.text(), RIVER);
    let places = RIVER.match_indices("bank").map(|(place, _)| {
        let area = passage.areas(place..place + 4)[0];
        explain(&look(&sight, area.center(), 1.0)).0
    });
    let meanings: Vec<String> = places.collect();
    assert!(has_any(&meanings[0], &["岸", "堤"]), "{meanings:?}");
    assert!(meanings[1].contains("銀行"), "{meanings:?}");
}

#[test]
#[ignore = "needs the download"]
fn idioms_are_understood_as_a_whole() {
    let text = "Honestly, we were prepared to write the whole thing off by the end of the week.";
    let sight = screen(
        "engine-idiom",
        &[(text, (100.0, 800.0), 34.0, 900.0)],
        BLACK,
        1.0,
    );
    let passage = &read(&TOOLS, &sight, Piece::Point((110, 820)), 1.0).unwrap()[0];
    let place = text.find("write").unwrap();
    let found = look(&sight, passage.areas(place..place + 5)[0].center(), 1.0);
    assert_eq!(
        (found.word.as_str(), found.sentence.as_str()),
        ("write", text)
    );
    let (meaning, _) = explain(&found);
    assert!(!meaning.contains('寫'), "{meaning}");
}

#[test]
#[ignore = "needs the download"]
fn subtitles_can_be_read_while_the_movie_goes_on() {
    let painter = Painter::new().unwrap();
    let text = "If you ask me, he only did it to save face.";
    for moment in 0..4 {
        let size = (1920, 420);
        let canvas = Canvas::draw(&painter, size, 1.0, |paper| {
            let style = Style {
                size: 40.0,
                bold: true,
                color: Color(0xFFFFFF, 1.0),
                language: "en",
            };
            paper.write(&painter.block(text, style, 560.0)?, 700.0, 270.0)
        });
        let mut picture = canvas.unwrap().picture();
        // Bright and dark spots that move behind the text.
        for (i, dot) in picture.dots.iter_mut().enumerate() {
            let (x, y) = ((i % 1920) as f32, (i / 1920) as f32);
            let wave = |a: f32, b: f32| ((x * a + y * b) / 60.0 + moment as f32 * 1.7).sin();
            let light = 85.0 + 35.0 * wave(1.0, 0.6) + 35.0 * wave(-0.4, 1.3) + (i * 7 % 23) as f32;
            let rest = 1.0 - dot[3] as f32 / 255.0;
            let colors = [0.8, 0.9, 1.1].map(|tint| (light * tint * rest) as u8);
            for (value, color) in dot.iter_mut().zip(colors) {
                *value = value.saturating_add(color);
            }
            dot[3] = 255;
        }
        common::save(&format!("engine-movie-{moment}"), &picture);
        let sight = sight(picture, 1.0);
        let passage = &read(&TOOLS, &sight, Piece::Point((720, 300)), 1.0).unwrap()[0];
        assert_eq!(passage.text(), text);
        let place = text.find("face").unwrap();
        let found = look(&sight, passage.areas(place..place + 4)[0].center(), 1.0);
        assert_eq!(
            (found.word.as_str(), found.sentence.as_str()),
            ("face", text)
        );
        if moment == 0 {
            explain(&found);
        }
    }
}

#[test]
#[ignore = "needs the download"]
fn many_languages_can_be_read() {
    let texts = [
        ("彼は最後まで諦めずに夢を追いかけた。", "諦"),
        ("그는 끝까지 포기하지 않고 꿈을 좇았다.", "꿈을"),
        ("Он не сдавался и до конца шёл к своей мечте.", "мечте"),
        ("Il a fini par lâcher prise, à contrecœur.", "contrecœur"),
        (
            "Der Zug fällt heute aus, weil das Gleis überschwemmt ist.",
            "Gleis",
        ),
        ("¿Por qué no me lo dijiste antes, si ya lo sabías?", "antes"),
    ];
    let place = |i: usize| (100.0, 60.0 + i as f32 * 90.0);
    let lines = texts.iter().enumerate();
    let lines: Vec<Text> = lines
        .map(|(i, (text, _))| (*text, place(i), 22.0, 900.0))
        .collect();
    let sight = screen("engine-languages", &lines, BLACK, 1.0);
    for (i, (text, word)) in texts.iter().enumerate() {
        let point = Piece::Point((110, place(i).1 as i32 + 14));
        let passage = &read(&TOOLS, &sight, point, 1.0).unwrap()[0];
        assert_eq!(passage.text(), *text);
        let start = text.chars().collect::<String>().find(word).unwrap();
        let start = text[..start].chars().count();
        let area = passage.areas(start..start + word.chars().count())[0];
        let found = look(&sight, area.center(), 1.0);
        assert!(found.word.starts_with(word), "{found:?}");
        explain(&found);
    }
}

#[test]
#[ignore = "needs the download"]
fn a_sentence_in_pieces_becomes_one() {
    // The second half stands somewhere else, with other text in between.
    let texts = [
        ("What nobody ever told him was", (100.0, 100.0), 20.0, 600.0),
        (
            "Weather: 24 degrees, light rain",
            (900.0, 300.0),
            20.0,
            600.0,
        ),
        (
            "that the house had been sold.",
            (1300.0, 700.0),
            20.0,
            600.0,
        ),
    ];
    let sight = screen("engine-pieces", &texts, WHITE, 1.0);
    let pieces = [
        Piece::Box(Area::new(90, 90, 400, 50)),
        Piece::Point((1350, 715)),
    ];
    let passages = pieces
        .map(|piece| read(&TOOLS, &sight, piece, 1.0).unwrap())
        .concat();
    let text = join(&passages);
    assert_eq!(
        text,
        "What nobody ever told him was that the house had been sold."
    );
    let answer = TOOLS
        .translator
        .translate(&text, "", *TO, &Stop::default(), |_| ());
    let answer = answer.unwrap();
    println!("  {text} = {answer}");
    assert!(answer.contains('賣') || answer.contains("售"), "{answer}");
    // Half a line is enough, too.
    let half = Piece::Box(Area::new(1290, 690, 140, 50));
    assert_eq!(
        join(&read(&TOOLS, &sight, half, 1.0).unwrap()),
        "that the house"
    );
}

#[test]
#[ignore = "needs the download"]
fn dense_screens_work_the_same() {
    let sight = screen(
        "engine-dense",
        &[(RIVER, (100.0, 100.0), 14.0, 420.0)],
        WHITE,
        1.5,
    );
    let passage = &read(&TOOLS, &sight, Piece::Point((165, 165)), 1.5).unwrap()[0];
    assert_eq!(passage.text(), RIVER);
    let place = RIVER.find("savings").unwrap();
    let area = passage.areas(place..place + 7)[0];
    assert_eq!(look(&sight, area.center(), 1.5).word, "savings");
}

#[test]
#[ignore = "needs the download"]
fn an_answer_nobody_needs_is_stopped() {
    let (stop, start) = (Stop::default(), Instant::now());
    let mut length = 0;
    let text = RIVER.repeat(4);
    let answer = TOOLS.translator.translate(&text, "", *TO, &stop, |text| {
        length = text.len();
        stop.stop();
    });
    assert_eq!(answer.unwrap().len(), length);
    println!("stopped after {length} bytes and {:?}", start.elapsed());
    assert!(length < 30);
    // The half answer is not kept. Whoever asks again gets a whole one.
    let answer = TOOLS
        .translator
        .translate(RIVER, "", *TO, &Stop::default(), |_| ());
    assert!(answer.unwrap().ends_with('。'));
}
