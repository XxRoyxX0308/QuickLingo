//! Drives the real window contents with simulated mouse and keyboard, off screen.
//! Set QUICKLINGO_SHOTS to a folder to also save screenshots.

use eframe::egui::{Key, Modifiers, Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use quicklingo::app::{QuickLingo, SIZE};
use quicklingo::kit::{Item, Kit};
use quicklingo::model::Model;
use quicklingo::shortcut::Shortcut;
use quicklingo::store::{Settings, Store};
use std::path::PathBuf;

/// This is no address, so the download fails right away.
fn nowhere(model: Model) -> Vec<Item> {
    vec![Item {
        url: "nowhere",
        file: model.file(),
        size: match model {
            Model::Best => 5_200_000_000,
            Model::Light => 1_400_000_000,
        },
        sha256: "0000",
        contents: None,
    }]
}

fn nothing(_: Model) -> Vec<Item> {
    Vec::new()
}

struct Window {
    harness: Harness<'static, Option<QuickLingo>>,
    folder: PathBuf,
}

impl Window {
    fn open(name: &str, items: fn(Model) -> Vec<Item>) -> Window {
        let name = format!("quicklingo-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        let store = Store::new(folder.clone());
        let settings = Settings {
            language: "zh-TW".to_owned().into(),
            model: Some(Model::Best),
            ..Settings::default()
        };
        store.save(&settings).unwrap();
        let place = folder.clone();
        let kits = move |model| Kit {
            folder: place.clone(),
            items: items(model),
        };
        let mut new = Some((store, kits));
        let harness = Harness::builder().with_size(SIZE).wgpu().build_ui_state(
            move |ui, app: &mut Option<QuickLingo>| match app {
                Some(app) => app.draw(ui),
                // Fonts take effect on the next frame, so draw nothing on the first one.
                None => {
                    let (store, kits) = new.take().unwrap();
                    let mut made = QuickLingo::new(Some(store), kits, false).unwrap();
                    made.attach(ui.ctx());
                    *app = Some(made);
                }
            },
            None,
        );
        let mut window = Window { harness, folder };
        window.harness.run_steps(4);
        window
    }

    fn click(&mut self, name: &str) {
        self.harness.get_by_label_contains(name).click();
        self.harness.run_steps(3);
    }

    fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.harness.key_press_modifiers(modifiers, key);
        self.harness.run_steps(3);
    }

    fn shows(&self, text: &str) -> bool {
        self.harness.query_by_label_contains(text).is_some()
    }

    fn saved(&self) -> Settings {
        Store::new(self.folder.clone()).load()
    }

    fn shot(&mut self, name: &str) {
        if let Some(folder) = std::env::var_os("QUICKLINGO_SHOTS") {
            let picture = self.harness.render().unwrap();
            picture
                .save(PathBuf::from(folder).join(format!("{name}.png")))
                .unwrap();
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn a_fresh_start_asks_for_the_download() {
    let mut window = Window::open("fresh", nowhere);
    assert!(window.shows("Download needed"));
    assert!(window.shows("5.2 GB"));
    window.shot("window-fresh");
    window
        .harness
        .get_by_role_and_label(Role::Button, "Download")
        .click();
    window.harness.run_steps(3);
    assert!(window.shows("0.0 of 5.2 GB"));
    window.shot("window-download");
    // It is tried a few times before it is given up.
    for _ in 0..100 {
        if window.shows("Go on with the download") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        window.harness.run_steps(1);
    }
    assert!(window.shows("The download did not work"));
    window.shot("window-failed");
}

#[test]
fn the_translator_can_be_changed() {
    let mut window = Window::open("translator", nowhere);
    assert!(window.shows("5.2 GB"));
    window.click("Translator: Best");
    window.shot("window-translators");
    window.click("Light, 1.4 GB");
    assert_eq!(window.saved().model, Some(Model::Light));
    assert!(window.shows("Translator: Light"));
    assert!(window.shows("downloaded once, 1.4 GB"));
    window.shot("window-light");
    // The best one is there already, so going back needs no download.
    std::fs::write(window.folder.join(Model::Best.file()), "").unwrap();
    window.click("Translator: Light");
    window.click("Best, 5.2 GB");
    assert!(window.shows("Ready") && !window.shows("Download needed"));
}

#[test]
fn keys_can_be_changed() {
    let mut window = Window::open("keys", nothing);
    assert!(window.shows("Ready"));
    window.shot("window-ready");
    window.click("Keys to look up a word: Alt+Q");
    assert!(window.shows("Press the new keys"));
    window.press(Modifiers::NONE, Key::A);
    assert!(window.shows("Use Ctrl or Alt"));
    window.shot("window-keys");
    window.press(Modifiers::ALT, Key::W);
    assert!(window.shows("used for the other one"));
    window.press(Modifiers::CTRL | Modifiers::SHIFT, Key::D);
    assert!(window.shows("Keys to look up a word: Ctrl+Shift+D"));
    assert_eq!(window.saved().word.names(), ["Ctrl", "Shift", "D"]);
    // Escape keeps the old ones.
    window.click("Keys to translate a passage: Alt+W");
    window.press(Modifiers::NONE, Key::Escape);
    assert!(window.shows("Keys to translate a passage: Alt+W"));
    assert_eq!(window.saved().passage, Shortcut::alt('W'));
}

#[test]
fn the_language_can_be_changed() {
    let mut window = Window::open("language", nothing);
    assert!(window.shows("You can't just table the motion"));
    window.click("Translate into Traditional Chinese");
    window.shot("window-languages");
    window.click("French");
    assert_eq!(window.saved().language.name(), "French");
    assert!(window.shows("Translate into French"));
    // The switch shows its new state. Nothing real is changed in tests.
    let switch = |window: &Window| {
        let switch = window.harness.get_by_role(Role::Switch);
        format!("{:?}", switch.accesskit_node().toggled())
    };
    let before = switch(&window);
    window.harness.get_by_role(Role::Switch).click();
    window.harness.run_steps(12);
    assert_ne!(before, switch(&window));
    window.shot("window-french");
}
