//! Draws cards with translations, without showing them.

mod common;

use quicklingo::bubble::Card;
use quicklingo::paint::Painter;

fn draw(name: &str, card: &Card, scale: f32) -> (usize, usize) {
    let painter = Painter::new().unwrap();
    let picture = card.draw(&painter, "zh-TW", scale).unwrap().picture();
    common::save(name, &picture);
    (picture.width, picture.height)
}

#[test]
fn cards_grow_with_their_text() {
    let mut card = Card {
        word: "slide".to_owned(),
        busy: true,
        ..Card::default()
    };
    let waiting = draw("card-waiting", &card, 1.0);
    card.meaning = "放任不管，睜一隻眼閉一隻眼".to_owned();
    let word = draw("card-word", &card, 1.0);
    card.sentence =
        "你不能只是把動議擱置，就指望大家睜一隻眼閉一隻眼，當作什麼事都沒發生過。".to_owned();
    let sentence = draw("card-sentence", &card, 1.0);
    assert!(waiting.0 < word.0 && waiting.1 == word.1);
    assert!(sentence.1 > word.1);
    // While the meaning is checked it is gray, and then it is marked in the sentence.
    card.meaning = "擱置".to_owned();
    card.guess = true;
    draw("card-guess", &card, 1.0);
    card.guess = false;
    draw("card-marked", &card, 1.0);
    // More than two lines are never shown.
    let short = card.sentence.clone();
    card.sentence = short.repeat(5);
    let long = draw("card-long", &card, 1.0);
    assert!(long.1 <= sentence.1);
    card.sentence = short;
    let dense = draw("card-dense", &card, 2.0);
    assert_eq!(dense, (sentence.0 * 2, sentence.1 * 2));
}

#[test]
fn a_passage_has_no_word() {
    let text = "「我們原本打算放棄它，」首席工程師說，她的職業生涯大多花在水壩上。她指出，一座建於 1911 年的結構早就該倒塌了。她認為，拯救它的是一層從未出現在任何圖紙上的黏土。\n沒有人在乎。";
    let card = Card {
        meaning: text.to_owned(),
        note: "Drag to add another piece  ·  Ctrl+C copies  ·  Esc closes".to_owned(),
        ..Card::default()
    };
    draw("card-passage", &card, 1.0);
}
