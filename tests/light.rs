//! Asks the light model about words and sentences with a known meaning. This needs the light model
//! in the usual folder of QuickLingo, and so it only runs when asked for:
//!
//!     cargo test --release --test light -- --ignored --nocapture

use quicklingo::lang::Language;
use quicklingo::model::Model;
use quicklingo::tools::default_folder;
use quicklingo::translator::{Stop, Translator};
use std::sync::LazyLock;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

static TRANSLATOR: LazyLock<Translator> = LazyLock::new(|| {
    let translator = Translator::new(default_folder().unwrap(), Model::Light);
    let start = Instant::now();
    translator.start("zh-TW".to_owned().into()).unwrap();
    println!("the translator was ready after {:?}", start.elapsed());
    translator
});

/// The translation of a sentence, and what a word in it means: at first, and with the translation.
fn look(sentence: &str, word: &str, language: Language) -> (String, String, String) {
    let (start, stop) = (Instant::now(), Stop::default());
    let place = sentence.find(word).unwrap();
    let place = place..place + word.len();
    let find = |translation: Option<&str>| {
        let place = place.clone();
        TRANSLATOR.find(sentence, place, translation, language, &stop)
    };
    let guess = find(None).unwrap();
    let first = start.elapsed();
    let translation = TRANSLATOR.translate(sentence, "", language, &stop, |_| ());
    let translation = translation.unwrap();
    let meaning = find(Some(&translation)).unwrap();
    println!(
        "{}: {word} = {guess} after {first:?}, {meaning} after {:?}, {translation}",
        language.name(),
        start.elapsed()
    );
    (guess, translation, meaning)
}

/// Small words and names are hard. The answer must not be the translation of everything.
#[test]
#[ignore = "needs the light model"]
fn only_the_word_is_explained() {
    let sentences = [
        "senators voted 61 to 38 early Thursday to approve a $480 billion package",
        "failed to push some refs to 'github.com:acme/app.git'",
        "this is a dirty hack",
        "Je n'arrive pas à croire qu'il ait posé un lapin à tout le monde",
    ];
    for sentence in sentences {
        for word in sentence.split(' ') {
            let (guess, _, meaning) = look(sentence, word, "zh-TW".to_owned().into());
            for answer in [guess, meaning] {
                let count = answer.chars().filter(|c| !c.is_ascii()).count();
                assert!(count <= 12, "{word}: {answer}");
            }
        }
    }
}

/// Other text on the screen helps with short texts, but only they are to be translated.
#[test]
#[ignore = "needs the light model"]
fn the_context_is_not_translated() {
    let labels = ["Logout", "Compose", "Filter", "Archive", "Bold", "Map"];
    let context = "Home\nSearch\nRedo\nBookmarks\nForward\nSkills";
    for code in ["de", "ja", "zh-TW"] {
        for label in labels {
            let (language, stop) = (code.to_owned().into(), Stop::default());
            let context = format!("{context}\n{label}");
            let mut shown = Vec::new();
            let answer = TRANSLATOR.translate(label, &context, language, &stop, |text| {
                shown.push(text.to_owned())
            });
            println!("{label} = {}", answer.unwrap());
            for text in shown {
                assert!(text.len() < 40 && !text.contains(['\n', '[']), "{text}");
            }
        }
    }
}

/// The mouse passes many words on its way to the one that matters.
#[test]
#[ignore = "needs the light model"]
fn words_on_the_way_are_left_out() {
    let language: Language = "zh-TW".to_owned().into();
    let sentence = "The farmers walked down to the bank of the river";
    let find = |word: &str, stop: &Stop| {
        let place = sentence.find(word).unwrap();
        let place = place..place + word.len();
        TRANSLATOR.find(sentence, place, None, language, stop)
    };
    let (first, passed) = (Stop::default(), Stop::default());
    std::thread::scope(|scope| {
        let (begun, wait) = channel();
        let (find, first, passed) = (&find, &first, &passed);
        scope.spawn(move || {
            let text = format!("{sentence}. ").repeat(9);
            TRANSLATOR.translate(&text, "", language, first, |_| begun.send(()).unwrap_or(()))
        });
        wait.recv().unwrap();
        let words = ["farmers", "walked", "down"];
        let words = words.map(|word| scope.spawn(move || find(word, passed)));
        std::thread::sleep(Duration::from_millis(50));
        passed.stop();
        first.stop();
        assert!(find("bank", &Stop::default()).unwrap().contains('岸'));
        for word in words {
            assert_eq!(word.join().unwrap().unwrap(), "");
        }
    });
}

#[test]
#[ignore = "needs the light model"]
fn words_are_found_in_the_translation() {
    let words = [
        ("She keeps her savings in a small bank.", "bank", "銀行"),
        ("They sat on the bank of the river.", "bank", "岸"),
        ("He has been under the weather all week.", "weather", "身體"),
        ("He was let go last month.", "go", "解"),
        ("Prices are in the red again.", "red", "虧|赤字|負"),
        (
            "The match was called off because of the rain.",
            "called",
            "取消",
        ),
        ("Pouvez-vous me donner un coup de main ?", "main", "幫"),
        ("Der Zug fällt heute aus.", "fällt", "停|取消"),
    ];
    let language = "zh-TW".to_owned().into();
    let is_right = |(sentence, word, right): &(&str, &str, &str)| {
        let (guess, _, meaning) = look(sentence, word, language);
        [guess, meaning].map(|meaning| {
            // One line, without the idiom behind it.
            assert!(!meaning.contains(['\n', '(', '（', '*']), "{meaning}");
            right.split('|').any(|right| meaning.contains(right))
        })
    };
    let right: Vec<[bool; 2]> = words.iter().map(is_right).collect();
    let count = |i: usize| right.iter().filter(|right| right[i]).count();
    // It is a small model, so not every answer has to be right.
    assert!(count(0) >= 5 && count(1) >= 7, "{right:?}");
}

#[test]
#[ignore = "needs the light model"]
fn answers_come_in_the_right_language() {
    let texts = [
        ("The new phone costs an arm and a leg.", "arm"),
        ("この店は毎週火曜日が定休日です。", "定休日"),
        ("버스를 놓쳐서 늦었어요.", "놓쳐서"),
        ("Il pleut des cordes depuis ce matin.", "cordes"),
    ];
    for language in Language::all() {
        let is_own = |c: char| match language.code() {
            "ar" => ('\u{600}'..='\u{6FF}').contains(&c),
            "el" => ('\u{370}'..='\u{3FF}').contains(&c),
            "he" => ('\u{590}'..='\u{5FF}').contains(&c),
            "hi" => ('\u{900}'..='\u{97F}').contains(&c),
            "ja" => ('\u{3040}'..='\u{9FFF}').contains(&c),
            "ko" => ('\u{AC00}'..='\u{D7AF}').contains(&c),
            "ru" | "uk" => ('\u{400}'..='\u{4FF}').contains(&c),
            "th" => ('\u{E00}'..='\u{E7F}').contains(&c),
            "zh-CN" | "zh-TW" => ('\u{4E00}'..='\u{9FFF}').contains(&c),
            _ => c < '\u{250}' || ('\u{1E00}'..='\u{1EFF}').contains(&c),
        };
        for (sentence, word) in texts {
            let (guess, translation, meaning) = look(sentence, word, language);
            for text in [&guess, &translation, &meaning] {
                let letters = text.chars().filter(|c| c.is_alphabetic()).count();
                let own = text.chars().filter(|c| c.is_alphabetic() && is_own(*c));
                assert!(own.count() * 10 >= letters * 8, "{text}");
            }
        }
    }
}

#[test]
#[ignore = "needs the light model"]
fn it_can_be_ended_while_it_starts() {
    let translator = Translator::new(default_folder().unwrap(), Model::Light);
    std::thread::scope(|scope| {
        let start = scope.spawn(|| translator.start("zh-TW".to_owned().into()));
        std::thread::sleep(std::time::Duration::from_millis(100));
        let end = Instant::now();
        translator.end();
        assert!(end.elapsed().as_secs() < 3, "{:?}", end.elapsed());
        assert!(start.join().unwrap().is_err());
    });
    assert!(translator.is_over() && translator.start("zh-TW".to_owned().into()).is_err());
}
