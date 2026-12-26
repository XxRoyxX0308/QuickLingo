//! QuickLingo, translates words and passages anywhere on the screen.

pub mod app;
pub mod bubble;
pub mod desk;
pub mod kit;
pub mod lang;
pub mod layer;
pub mod light;
pub mod look;
pub mod model;
pub mod ocr;
pub mod paint;
pub mod passage;
pub mod pick;
pub mod picture;
pub mod screen;
pub mod shortcut;
pub mod sight;
pub mod store;
pub mod system;
pub mod theme;
pub mod tools;
pub mod translator;
pub mod tray;

/// Errors are sentences that can be shown as they are.
pub type Result<T> = std::result::Result<T, String>;
