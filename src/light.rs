//! How to ask the light model. It translates sentences well, but does not get along with single
//! words. So it translates the sentence first. Then it is shown a few examples, and only has to
//! say which part of the translation belongs to the word.

use crate::lang::Language;
use std::ops::Range;

/// A sentence with an interesting word, and the idiom that this belongs to, if there is one.
type Sentence = (&'static str, &'static str, &'static str);

const BEANS: Sentence = (
    "He finally spilled the beans about the party.",
    "beans",
    "spill the beans",
);
const BACK: Sentence = (
    "Please back up the files before the update.",
    "back",
    "back up",
);
const SALADES: Sentence = (
    "Il a raconté des salades à ses parents.",
    "salades",
    "raconter des salades",
);
const DAUMEN: Sentence = (
    "Sie hat mir die Daumen gedrückt.",
    "Daumen",
    "die Daumen drücken",
);
const ABRE: Sentence = ("La tienda abre a las nueve.", "abre", "");

/// The sentences for a language. None of them is in that language itself.
fn sentences(code: &str) -> [Sentence; 3] {
    match code {
        "en" => [SALADES, DAUMEN, ABRE],
        "fr" => [BEANS, BACK, DAUMEN],
        _ => [BEANS, BACK, SALADES],
    }
}

/// The translation of each sentence, and what its word means.
type Answers = [(&'static str, &'static str); 3];

const ANSWERS: [(&str, Answers); 24] = [
    (
        "ar",
        [
            ("لقد أفشى أخيرًا سر الحفلة.", "أفشى السر"),
            (
                "يرجى عمل نسخة احتياطية من الملفات قبل التحديث.",
                "عمل نسخة احتياطية",
            ),
            ("لقد كذب على والديه.", "الكذب"),
        ],
    ),
    (
        "cs",
        [
            (
                "Nakonec prozradil tajemství o té oslavě.",
                "prozradit tajemství",
            ),
            ("Před aktualizací si prosím zálohujte soubory.", "zálohovat"),
            ("Svým rodičům lhal.", "lhát"),
        ],
    ),
    (
        "nl",
        [
            (
                "Hij heeft eindelijk het geheim van het feest verklapt.",
                "een geheim verklappen",
            ),
            (
                "Maak een back-up van de bestanden vóór de update.",
                "een back-up maken",
            ),
            (
                "Hij heeft zijn ouders leugens verteld.",
                "leugens vertellen",
            ),
        ],
    ),
    (
        "en",
        [
            ("He told his parents lies.", "tell lies"),
            ("She kept her fingers crossed for me.", "wish someone luck"),
            ("The shop opens at nine.", "opens"),
        ],
    ),
    (
        "fr",
        [
            (
                "Il a fini par révéler le secret de la fête.",
                "révéler un secret",
            ),
            (
                "Veuillez sauvegarder les fichiers avant la mise à jour.",
                "sauvegarder",
            ),
            (
                "Elle a croisé les doigts pour moi.",
                "souhaiter bonne chance",
            ),
        ],
    ),
    (
        "de",
        [
            (
                "Er hat das Geheimnis um die Party endlich verraten.",
                "ein Geheimnis verraten",
            ),
            ("Bitte sichern Sie die Dateien vor dem Update.", "sichern"),
            ("Er hat seinen Eltern Lügen erzählt.", "Lügen erzählen"),
        ],
    ),
    (
        "el",
        [
            (
                "Τελικά αποκάλυψε το μυστικό για το πάρτι.",
                "αποκαλύπτω ένα μυστικό",
            ),
            (
                "Δημιουργήστε αντίγραφα ασφαλείας των αρχείων πριν από την ενημέρωση.",
                "δημιουργώ αντίγραφα ασφαλείας",
            ),
            ("Είπε ψέματα στους γονείς του.", "λέω ψέματα"),
        ],
    ),
    (
        "he",
        [
            ("הוא סוף סוף גילה את הסוד על המסיבה.", "לגלות סוד"),
            ("אנא גבו את הקבצים לפני העדכון.", "לגבות"),
            ("הוא סיפר שקרים להוריו.", "לספר שקרים"),
        ],
    ),
    (
        "hi",
        [
            ("आख़िरकार उसने पार्टी का राज़ खोल दिया।", "राज़ खोलना"),
            ("कृपया अपडेट से पहले फ़ाइलों का बैकअप लें।", "बैकअप लेना"),
            ("उसने अपने माता-पिता से झूठ बोला।", "झूठ बोलना"),
        ],
    ),
    (
        "id",
        [
            (
                "Dia akhirnya membocorkan rahasia tentang pesta itu.",
                "membocorkan rahasia",
            ),
            ("Harap cadangkan berkas sebelum pembaruan.", "mencadangkan"),
            ("Dia berbohong kepada orang tuanya.", "berbohong"),
        ],
    ),
    (
        "it",
        [
            (
                "Alla fine ha svelato il segreto della festa.",
                "svelare un segreto",
            ),
            (
                "Esegui il backup dei file prima dell'aggiornamento.",
                "eseguire il backup",
            ),
            ("Ha raccontato bugie ai suoi genitori.", "raccontare bugie"),
        ],
    ),
    (
        "ja",
        [
            ("彼はついにパーティーの秘密をばらした。", "秘密をばらす"),
            (
                "更新の前にファイルをバックアップしてください。",
                "バックアップする",
            ),
            ("彼は両親に嘘をついた。", "嘘をつく"),
        ],
    ),
    (
        "ko",
        [
            ("그는 결국 파티의 비밀을 누설했다.", "비밀을 누설하다"),
            ("업데이트하기 전에 파일을 백업하세요.", "백업하다"),
            ("그는 부모님께 거짓말을 했다.", "거짓말을 하다"),
        ],
    ),
    (
        "pl",
        [
            ("W końcu zdradził sekret przyjęcia.", "zdradzić sekret"),
            (
                "Przed aktualizacją wykonaj kopię zapasową plików.",
                "wykonać kopię zapasową",
            ),
            ("Okłamał swoich rodziców.", "kłamać"),
        ],
    ),
    (
        "pt",
        [
            (
                "Ele finalmente revelou o segredo da festa.",
                "revelar um segredo",
            ),
            (
                "Faça backup dos arquivos antes da atualização.",
                "fazer backup",
            ),
            ("Ele contou mentiras aos pais.", "contar mentiras"),
        ],
    ),
    (
        "ro",
        [
            (
                "În cele din urmă a dezvăluit secretul petrecerii.",
                "a dezvălui un secret",
            ),
            (
                "Faceți o copie de rezervă a fișierelor înainte de actualizare.",
                "a face o copie de rezervă",
            ),
            ("Le-a spus minciuni părinților săi.", "a spune minciuni"),
        ],
    ),
    (
        "ru",
        [
            ("Он наконец выдал секрет вечеринки.", "выдать секрет"),
            (
                "Сделайте резервную копию файлов перед обновлением.",
                "сделать резервную копию",
            ),
            ("Он наврал своим родителям.", "наврать"),
        ],
    ),
    (
        "zh-CN",
        [
            ("他终于泄露了派对的秘密。", "泄露秘密"),
            ("请在更新前先备份文件。", "备份"),
            ("他对父母说了谎。", "说谎"),
        ],
    ),
    (
        "es",
        [
            (
                "Por fin reveló el secreto de la fiesta.",
                "revelar un secreto",
            ),
            (
                "Haga una copia de seguridad de los archivos antes de la actualización.",
                "hacer una copia de seguridad",
            ),
            ("Les contó mentiras a sus padres.", "contar mentiras"),
        ],
    ),
    (
        "th",
        [
            ("ในที่สุดเขาก็เปิดเผยความลับเรื่องงานเลี้ยง", "เปิดเผยความลับ"),
            ("โปรดสำรองไฟล์ก่อนการอัปเดต", "สำรองข้อมูล"),
            ("เขาโกหกพ่อแม่ของเขา", "โกหก"),
        ],
    ),
    (
        "zh-TW",
        [
            ("他終於洩漏了派對的秘密。", "洩漏秘密"),
            ("請在更新前先備份檔案。", "備份"),
            ("他對父母說了謊。", "說謊"),
        ],
    ),
    (
        "tr",
        [
            (
                "Sonunda partinin sırrını açığa vurdu.",
                "sırrı açığa vurmak",
            ),
            (
                "Lütfen güncellemeden önce dosyaları yedekleyin.",
                "yedeklemek",
            ),
            ("Anne babasına yalan söyledi.", "yalan söylemek"),
        ],
    ),
    (
        "uk",
        [
            ("Він нарешті розкрив таємницю вечірки.", "розкрити таємницю"),
            (
                "Зробіть резервну копію файлів перед оновленням.",
                "зробити резервну копію",
            ),
            ("Він збрехав своїм батькам.", "збрехати"),
        ],
    ),
    (
        "vi",
        [
            (
                "Cuối cùng anh ấy đã tiết lộ bí mật về bữa tiệc.",
                "tiết lộ bí mật",
            ),
            ("Vui lòng sao lưu các tệp trước khi cập nhật.", "sao lưu"),
            ("Anh ấy đã nói dối bố mẹ mình.", "nói dối"),
        ],
    ),
];

/// The question for a whole text. `context` is text around it, or empty. Asked in English, the
/// model sometimes answers in Japanese instead of Chinese. In Chinese that does not happen.
pub fn text(text: &str, context: &str, language: Language) -> Option<String> {
    let name = match language.code() {
        "zh-TW" => "繁体中文",
        "zh-CN" => "简体中文",
        _ => return None,
    };
    // The words that the model has been trained with.
    Some(if context.is_empty() {
        format!("将以下文本翻译为{name}，注意只需要输出翻译后的结果，不要额外解释：\n\n{text}")
    } else {
        format!(
            "【背景信息】\n{context}\n\n请结合背景信息将以下文本翻译为{name}，\
             注意只需要输出翻译后的结果，不要额外解释。\n\n【待翻译文本】\n{text}"
        )
    })
}

/// What to do with the examples. Without this, a guess is often the translation of everything.
fn order(language: Language) -> String {
    match language.code() {
        "zh-TW" => "每句話裡都有一個用 ** 標出的詞。只用繁體中文回答這個詞在句中的意思，\
                    不要翻譯整句話。"
            .to_owned(),
        "zh-CN" => {
            "每句话里都有一个用 ** 标出的词。只回答这个词在句中的意思，不要翻译整句话。".to_owned()
        }
        _ => format!(
            "One word in each sentence is marked with **. Say in {} what only this word means \
             there. Do not translate the whole sentence.",
            language.for_model()
        ),
    }
}

/// The question for a word: examples with their answers, one after the other, and the real one at
/// the end. The answer is over as soon as a bracket comes. Without the translation of the sentence
/// it is only a good guess, but that comes sooner.
pub fn word(
    sentence: &str,
    word: Range<usize>,
    translation: Option<&str>,
    language: Language,
) -> Vec<String> {
    let ask = |sentence: &str, word: Range<usize>, translation: &str| {
        let (before, after) = (&sentence[..word.start], &sentence[word.end..]);
        let word = &sentence[word];
        format!("{before}**{word}**{after}\n{translation}\n\"{word}\" =")
    };
    let with = |text: &str| translation.map_or(String::new(), |_| format!("= {text}\n"));
    let mut talk = Vec::new();
    let answers = ANSWERS.iter().find(|(code, _)| *code == language.code());
    let answers = answers.map(|(_, answers)| answers).into_iter().flatten();
    for ((example, word, idiom), (translation, meaning)) in
        sentences(language.code()).into_iter().zip(answers)
    {
        let start = example.find(word).unwrap_or(0);
        talk.push(ask(example, start..start + word.len(), &with(translation)));
        talk.push(if idiom.is_empty() {
            (*meaning).to_owned()
        } else {
            format!("{meaning} ({idiom})")
        });
    }
    talk.push(ask(sentence, word, &with(translation.unwrap_or_default())));
    if translation.is_none() {
        talk[0] = format!("{}\n\n{}", order(language), talk[0]);
    }
    talk
}

/// Whether the translation of a short text has the context in it, too. That happens now and then.
pub fn has_context(answer: &str, text: &str) -> bool {
    let has_title = answer.starts_with(['[', '【']) || answer.contains('\n');
    has_title || is_too_long(answer, text, text)
}

/// Only the meaning, for answers such as `**bank**` or `"bank" = shore`.
pub fn tidy(answer: &str) -> String {
    let meaning = answer.rsplit(" = ").next().unwrap_or_default();
    let meaning = meaning.replace("**", "");
    meaning.trim_matches(['`', '"', ' ']).to_owned()
}

/// Whether an answer has to be wrong, since it is too long for the meaning of a word. Sometimes
/// the model translates everything around the word, too, or explains the grammar.
pub fn is_too_long(answer: &str, sentence: &str, word: &str) -> bool {
    // Such letters say more than Latin ones.
    let is_chinese = |c: char| ('\u{3400}'..='\u{9FFF}').contains(&c);
    let is_korean = |c: char| ('\u{AC00}'..='\u{D7AF}').contains(&c);
    let weight = |c: char| {
        if is_chinese(c) {
            3
        } else {
            1 + usize::from(is_korean(c))
        }
    };
    let length = |text: &str| text.chars().map(weight).sum::<usize>();
    let usual = if answer.contains(is_chinese) {
        (length(sentence) / 2).clamp(15, 36)
    } else {
        36
    };
    length(answer) > usual.max(length(word) * 3 / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_examples_for_all_languages() {
        for language in Language::all() {
            let talk = word("It is red.", 6..9, Some("..."), language);
            assert_eq!(talk.len(), 7, "{}", language.name());
            assert_eq!(talk[6], "It is **red**.\n= ...\n\n\"red\" =");
            let talk = word("It is red.", 6..9, None, language);
            assert_eq!(talk[6], "It is **red**.\n\n\"red\" =");
            assert!(talk[0].contains(" **") && talk[0].contains("\n\n"));
            let (_, answers) = ANSWERS.iter().find(|(c, _)| *c == language.code()).unwrap();
            for ((sentence, word, _), (_, meaning)) in
                sentences(language.code()).iter().zip(answers)
            {
                assert!(!is_too_long(meaning, sentence, word), "{meaning}");
            }
        }
        for (sentence, word, _) in [BEANS, BACK, SALADES, DAUMEN, ABRE] {
            assert!(sentence.contains(word));
        }
    }

    #[test]
    fn answers_about_the_whole_sentence_are_found() {
        let sentence = "senators voted 61 to 38 early Thursday to approve a $480 billion package";
        let is_wrong = |answer: &str, word: &str| is_too_long(answer, sentence, word);
        assert!(is_wrong(
            "參議員們在週四早些時候以61票對38票投票",
            "senators"
        ));
        assert!(is_wrong("在這句話中，\"to\" 是介詞，表示目的", "to"));
        assert!(!is_wrong("參議員", "senators"));
        assert!(!is_wrong("忙得連貓的手都想借", "猫"));
        assert!(is_too_long(
            "這個網格是如何運作的",
            "How the grid works",
            "the"
        ));
        // Long words can have long meanings.
        let word = "Donaudampfschifffahrtsgesellschaft";
        assert!(!is_too_long("多瑙河蒸汽船航運公司", word, word));
    }

    #[test]
    fn translations_with_the_context_are_found() {
        assert!(has_context("[Quelltext] Kopieren", "Copy"));
        assert!(has_context("Startseite\nSuchen\nKopieren", "Copy"));
        assert!(has_context(
            "主頁、搜尋、重做、書籤、轉寄、技能、登出",
            "Log out"
        ));
        assert!(!has_context("登出", "Log out"));
        assert!(!has_context(
            "Alle Benachrichtigungen ausschalten",
            "Mute notifications"
        ));
    }

    #[test]
    fn only_the_meaning_is_kept() {
        assert_eq!(tidy("**現行**分支"), "現行分支");
        assert_eq!(tidy("`str` = 字串"), "字串");
        assert_eq!(tidy(" `None`"), "None");
        assert_eq!(tidy("shore, bank"), "shore, bank");
        assert_eq!(tidy(""), "");
    }
}
