//! The languages to translate to.

use serde::{Deserialize, Serialize};
use windows::Win32::Globalization::GetUserDefaultLocaleName;

/// Its place in the list below. Settings contain the code, so that the list can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "&'static str")]
pub struct Language(usize);

/// Code, name, and the name for the model if that has to be more exact.
const ALL: [(&str, &str, &str); 24] = [
    ("ar", "Arabic", ""),
    ("cs", "Czech", ""),
    ("nl", "Dutch", ""),
    ("en", "English", ""),
    ("fr", "French", ""),
    ("de", "German", ""),
    ("el", "Greek", ""),
    ("he", "Hebrew", ""),
    ("hi", "Hindi", ""),
    ("id", "Indonesian", ""),
    ("it", "Italian", ""),
    ("ja", "Japanese", ""),
    ("ko", "Korean", ""),
    ("pl", "Polish", ""),
    ("pt", "Portuguese", ""),
    ("ro", "Romanian", ""),
    ("ru", "Russian", ""),
    ("zh-CN", "Simplified Chinese", ""),
    ("es", "Spanish", ""),
    ("th", "Thai", ""),
    (
        "zh-TW",
        "Traditional Chinese",
        "Traditional Chinese (Taiwan)",
    ),
    ("tr", "Turkish", ""),
    ("uk", "Ukrainian", ""),
    ("vi", "Vietnamese", ""),
];

impl Language {
    pub fn all() -> impl Iterator<Item = Language> {
        (0..ALL.len()).map(Language)
    }

    pub fn code(self) -> &'static str {
        ALL[self.0].0
    }

    pub fn name(self) -> &'static str {
        ALL[self.0].1
    }

    pub fn for_model(self) -> &'static str {
        let (_, name, exact) = ALL[self.0];
        if exact.is_empty() { name } else { exact }
    }

    /// Finds the best one for a code of Windows, such as "de-AT" or "zh-Hant-HK".
    fn matching(code: &str) -> Language {
        let parts: Vec<&str> = code.split('-').collect();
        let code = match parts[0] {
            "zh" if parts[1..]
                .iter()
                .any(|p| ["Hant", "TW", "HK", "MO"].contains(p)) =>
            {
                "zh-TW"
            }
            "zh" => "zh-CN",
            language => language,
        };
        let find = |code: &str| Language::all().find(|language| language.code() == code);
        find(code).or_else(|| find("en")).expect("English is there")
    }
}

/// The language of the person at the computer.
impl Default for Language {
    fn default() -> Language {
        let mut name = [0; 85];
        let length = unsafe { GetUserDefaultLocaleName(&mut name) }.max(1) as usize;
        Language::matching(&String::from_utf16_lossy(&name[..length - 1]))
    }
}

impl From<String> for Language {
    fn from(code: String) -> Language {
        Language::matching(&code)
    }
}

impl From<Language> for &'static str {
    fn from(language: Language) -> &'static str {
        language.code()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_of_windows_are_understood() {
        let name = |code: &str| Language::matching(code).name();
        assert_eq!(name("zh-TW"), "Traditional Chinese");
        assert_eq!(name("zh-Hant-HK"), "Traditional Chinese");
        assert_eq!(name("zh-Hans-SG"), "Simplified Chinese");
        assert_eq!(name("de-AT"), "German");
        assert_eq!(name("tlh"), "English");
        for language in Language::all() {
            assert_eq!(Language::matching(language.code()), language);
        }
    }

    #[test]
    fn the_list_is_easy_to_search() {
        assert!(ALL.is_sorted_by_key(|(_, name, _)| name));
    }
}
