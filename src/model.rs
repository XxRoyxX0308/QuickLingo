//! The language models to choose from.

use crate::system;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    /// Understands idioms, but is slow without a good graphics card.
    Best,
    /// Four times smaller, for all other computers.
    Light,
}

impl Model {
    pub const ALL: [Model; 2] = [Model::Best, Model::Light];

    pub fn name(self) -> &'static str {
        match self {
            Model::Best => "Best",
            Model::Light => "Light",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Model::Best => "Knows more idioms, but needs a good graphics card.",
            Model::Light => "Misses some idioms, but runs on most computers.",
        }
    }

    /// The name of its file.
    pub const fn file(self) -> &'static str {
        match self {
            Model::Best => "translate.gguf",
            Model::Light => "translate-light.gguf",
        }
    }

    /// The one that suits this computer.
    pub fn suggested() -> Model {
        let (computer, card) = system::memory();
        Model::suiting(computer, card)
    }

    /// Takes the gigabytes of memory that the computer and its graphics card have. Both are a bit
    /// less than what it says on the box.
    fn suiting(computer: f32, card: f32) -> Model {
        if computer > 12.0 && card > 7.0 {
            Model::Best
        } else {
            Model::Light
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_good_computers_get_the_best_one() {
        assert_eq!(Model::suiting(31.8, 11.8), Model::Best);
        assert_eq!(Model::suiting(15.9, 7.8), Model::Best);
        // A laptop without a graphics card of its own, and an old computer with a new card.
        assert_eq!(Model::suiting(31.8, 0.1), Model::Light);
        assert_eq!(Model::suiting(7.9, 7.8), Model::Light);
    }
}
