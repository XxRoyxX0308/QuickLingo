//! The window: which keys to press, which language to translate to and with which model, and the
//! first download.

use crate::desk::{Desk, Event, Notice};
use crate::kit::{Download, Kit};
use crate::lang::Language;
use crate::model::Model;
use crate::shortcut::Shortcut;
use crate::store::{Settings, Store};
use crate::tools::Tools;
use crate::translator::Translator;
use crate::{Result, system, theme};
use eframe::egui::{self, Align, Key, Layout, RichText, Role, Ui, ViewportCommand, WidgetInfo};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub const SIZE: [f32; 2] = [500.0, 668.0];

/// Sentences to try it out, in which single words do not mean what they usually do.
const SAMPLES: [(&str, &str); 3] = [
    (
        "en",
        "You can't just table the motion and expect everyone to let it slide.",
    ),
    (
        "ja",
        "猫の手も借りたいほど忙しいのに、彼は顔が広いから断れない。",
    ),
    ("de", "Der Zug fällt heute aus, und ich habe die Nase voll."),
];

/// What there is to do before translating works.
enum Stage {
    /// The download was not started, or something went wrong with it.
    Missing(Option<String>),
    Downloading(Download),
    Loading(Receiver<Result<()>>),
    Ready,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    Word,
    Passage,
}

pub struct QuickLingo {
    store: Option<Store>,
    settings: Settings,
    /// What each model needs, and what is needed for the chosen one.
    kits: Box<dyn Fn(Model) -> Kit>,
    kit: Kit,
    suggested: Model,
    translator: Option<Arc<Translator>>,
    stage: Stage,
    /// `None` in tests, which do not use the real keyboard and screen.
    desk: Option<Desk>,
    notices: Receiver<Notice>,
    /// The window is opened later than everything else.
    window: Arc<OnceLock<egui::Context>>,
    /// Whether the shortcuts work, or other apps use them.
    works: [bool; 2],
    /// The one that new keys are chosen for, and what was wrong with the last ones.
    choosing: Option<Job>,
    problem: Option<&'static str>,
    starts_with_windows: bool,
}

impl QuickLingo {
    /// Without `live`, nothing outside of the window is touched.
    pub fn new(
        store: Option<Store>,
        kits: impl Fn(Model) -> Kit + 'static,
        live: bool,
    ) -> Result<QuickLingo> {
        let mut settings = store.as_ref().map(Store::load).unwrap_or_default();
        let suggested = Model::suggested();
        let model = settings.model.unwrap_or_else(|| {
            // The first versions had no choice, and always loaded the best one.
            let mut all = Model::ALL.into_iter();
            let there = all.find(|model| kits(*model).is_nearly_installed());
            there.unwrap_or(suggested)
        });
        settings.model = Some(model);
        let window = Arc::new(OnceLock::<egui::Context>::new());
        let (tell, notices) = channel();
        let awake = window.clone();
        let notify = move |notice| {
            let _ = tell.send(notice);
            if let Some(window) = awake.get() {
                window.request_repaint();
            }
        };
        let desk = live.then(|| Desk::start(settings, notify)).transpose()?;
        let mut app = QuickLingo {
            store,
            settings,
            stage: Stage::Missing(None),
            desk,
            notices,
            window,
            works: [true; 2],
            choosing: None,
            problem: None,
            starts_with_windows: live && system::starts_with_windows(),
            kit: kits(model),
            kits: Box::new(kits),
            suggested,
            translator: None,
        };
        if app.kit.is_nearly_installed() {
            app.load();
        }
        Ok(app)
    }

    /// For a start without a window. Waits until someone wants to see it, and returns whether
    /// that has happened, or QuickLingo should end.
    pub fn wait(&mut self) -> bool {
        // Without the download, there is nothing to wait for.
        while !matches!(self.stage, Stage::Missing(_)) {
            match self.notices.recv() {
                Ok(Notice::Shortcuts { word, passage }) => self.works = [word, passage],
                Ok(Notice::Open) => return true,
                Ok(Notice::Quit) | Err(_) => return false,
            }
        }
        true
    }

    /// Prepares the window.
    pub fn attach(&mut self, ctx: &egui::Context) {
        theme::apply(ctx);
        let _ = self.window.set(ctx.clone());
    }

    fn model(&self) -> Model {
        self.settings.model.unwrap_or(self.suggested)
    }

    /// Loads the tools in the background, and first the little that an update may need. Until then,
    /// the old ones keep working.
    fn load(&mut self) {
        let Some(desk) = &self.desk else {
            self.stage = Stage::Ready;
            return;
        };
        let (done, wait) = channel();
        self.stage = Stage::Loading(wait);
        let (mailbox, kit) = (desk.mailbox(), self.kit.clone());
        let window = self.window.clone();
        let translator = Arc::new(Translator::new(kit.folder.clone(), self.model()));
        let old = self.translator.replace(translator.clone());
        let language = self.settings.language;
        std::thread::spawn(move || {
            let load = || {
                kit.complete()?;
                let tools = Arc::new(Tools::load(&kit.folder, translator.clone())?);
                // Both together may be too much for the memory.
                if let Some(old) = old {
                    old.end();
                }
                if translator.is_over() {
                    return Ok(());
                }
                // From here on, translations only have to wait for the translator.
                mailbox.send(Event::Tools(tools.clone()));
                tools.translator.start(language)
            };
            let _ = done.send(load());
            if let Some(window) = window.get() {
                window.request_repaint();
            }
        });
    }

    /// Takes care of everything that happened. Also works while the window is hidden.
    fn update(&mut self, ctx: &egui::Context) {
        while let Ok(notice) = self.notices.try_recv() {
            match notice {
                Notice::Shortcuts { word, passage } => self.works = [word, passage],
                Notice::Open => {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Notice::Quit => self.quit(),
            }
        }
        match &self.stage {
            Stage::Downloading(download) => {
                if let Some(outcome) = download.outcome() {
                    match outcome {
                        Ok(()) => self.load(),
                        Err(error) => self.stage = Stage::Missing(Some(error)),
                    }
                }
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            Stage::Loading(wait) => {
                if let Ok(outcome) = wait.try_recv() {
                    self.stage = outcome.map_or_else(Stage::Failed, |()| Stage::Ready);
                }
            }
            _ => {}
        }
    }

    /// Ends the program right here, because a hidden window cannot be closed.
    fn quit(&mut self) -> ! {
        // Takes the icon and the translator away.
        self.desk = None;
        std::process::exit(0);
    }

    fn save(&self) {
        if let Some(store) = &self.store {
            // The choices work anyway, until the next start.
            let _ = store.save(&self.settings);
        }
        self.tell(Event::Settings(self.settings));
    }

    fn tell(&self, event: Event) {
        if let Some(desk) = &self.desk {
            desk.send(event);
        }
    }

    /// Draws everything into the window.
    pub fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.update(&ctx);
        self.catch_keys(&ctx);
        let margin = egui::Margin::symmetric(28, 18);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::CARD).inner_margin(margin))
            .show(ui, |ui| {
                self.head(ui);
                self.shortcut(ui, Job::Word);
                self.shortcut(ui, Job::Passage);
                self.language(ui);
                self.translator(ui);
                self.start_with_windows(ui);
                ui.add_space(10.0);
                self.state(ui);
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| self.foot(ui));
            });
    }

    fn head(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("QuickLingo");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (color, text) = match self.stage {
                    Stage::Missing(_) => (theme::RULE, "Download needed"),
                    Stage::Downloading(_) => (theme::MARKER, "Downloading"),
                    Stage::Loading(_) => (theme::MARKER, "Getting ready"),
                    Stage::Ready => (egui::Color32::from_rgb(0x3F, 0xA3, 0x5B), "Ready"),
                    Stage::Failed(_) => (theme::RULE, "Not working"),
                };
                theme::status(ui, color, text);
            });
        });
        ui.add_space(4.0);
        theme::line(ui, theme::RULE, 1.5);
        ui.add_space(8.0);
    }

    /// A row with a name and an explanation on the left, and something to use on the right.
    fn row(ui: &mut Ui, name: &str, about: &str, right: impl FnOnce(&mut Ui)) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.set_min_height(48.0);
            ui.allocate_ui_with_layout(
                egui::vec2(245.0, 48.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new(name)
                            .font(theme::bold(16.0))
                            .color(theme::INK),
                    );
                    ui.add(egui::Label::new(theme::soft(about)).wrap());
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), right);
        });
        ui.add_space(4.0);
        theme::line(ui, theme::LINE, 1.0);
    }

    fn shortcut(&mut self, ui: &mut Ui, job: Job) {
        let (name, about, keys, works) = match job {
            Job::Word => (
                "Look up a word",
                "Hold the keys and point at the word.",
                self.settings.word,
                self.works[0],
            ),
            Job::Passage => (
                "Translate a passage",
                "Press the keys, then drag over the text. It can have several pieces.",
                self.settings.passage,
                self.works[1],
            ),
        };
        let mut clicked = false;
        Self::row(ui, name, about, |ui| {
            if self.choosing == Some(job) {
                ui.label(RichText::new("Press the new keys").font(theme::bold(15.0)));
            } else {
                let names = keys.names();
                let label = format!("Keys to {}: {}", name.to_lowercase(), names.join("+"));
                clicked = theme::keys(ui, &names, &label).clicked();
            }
        });
        if self.choosing == Some(job)
            && let Some(problem) = self.problem
        {
            ui.label(theme::alert(problem));
        } else if !works && self.choosing.is_none() {
            ui.label(theme::alert(
                "Another app uses these keys. Click them to choose others.",
            ));
        }
        if clicked {
            self.choosing = Some(job);
            self.problem = None;
            // Otherwise the old keys would do something, instead of being chosen again.
            self.tell(Event::Shortcuts(false));
        }
    }

    /// Waits for the new keys after the old ones were clicked.
    fn catch_keys(&mut self, ctx: &egui::Context) {
        let Some(job) = self.choosing else { return };
        if !ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
            return self.stop_choosing();
        }
        let pressed = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, held)) = pressed else { return };
        if key == Key::Escape {
            return self.stop_choosing();
        }
        let keys = Shortcut {
            ctrl: held.ctrl,
            alt: held.alt,
            shift: held.shift,
            key: number_of(key).unwrap_or(0),
        };
        let (own, other) = match job {
            Job::Word => (&mut self.settings.word, self.settings.passage),
            Job::Passage => (&mut self.settings.passage, self.settings.word),
        };
        if keys.key == 0 || !keys.is_sensible() {
            self.problem = Some("Use Ctrl or Alt with a letter or a digit, or one of the F keys.");
        } else if keys == other {
            self.problem = Some("These keys are used for the other one.");
        } else {
            *own = keys;
            self.save();
            self.stop_choosing();
        }
    }

    fn stop_choosing(&mut self) {
        self.choosing = None;
        self.problem = None;
        self.tell(Event::Shortcuts(true));
    }

    fn language(&mut self, ui: &mut Ui) {
        let mut language = self.settings.language;
        let about = "From almost any other language.";
        Self::row(ui, "Translate into", about, |ui| {
            let response = egui::ComboBox::from_id_salt("language")
                .selected_text(language.name())
                .width(170.0)
                .height(330.0)
                .show_ui(ui, |ui| {
                    for choice in Language::all() {
                        ui.selectable_value(&mut language, choice, choice.name());
                    }
                })
                .response;
            let label = format!("Translate into {}", language.name());
            response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, &label));
        });
        if language != self.settings.language {
            self.settings.language = language;
            self.save();
        }
    }

    fn translator(&mut self, ui: &mut Ui) {
        let old = self.model();
        let mut model = old;
        Self::row(ui, "Translator", old.about(), |ui| {
            let response = egui::ComboBox::from_id_salt("translator")
                .selected_text(old.name())
                .width(170.0)
                .show_ui(ui, |ui| {
                    for choice in Model::ALL {
                        let size = gigabytes((self.kits)(choice).megabytes());
                        let mut text = format!("{}, {size} GB", choice.name());
                        if choice == self.suggested {
                            text.push_str(", suggested for this computer");
                        }
                        ui.selectable_value(&mut model, choice, text);
                    }
                })
                .response;
            let label = format!("Translator: {}", old.name());
            response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, &label));
        });
        if model != old {
            self.settings.model = Some(model);
            self.save();
            self.kit = (self.kits)(model);
            self.stage = Stage::Missing(None);
            if self.kit.is_nearly_installed() {
                self.load();
            }
        }
    }

    fn start_with_windows(&mut self, ui: &mut Ui) {
        let mut on = self.starts_with_windows;
        let name = "Start with Windows";
        Self::row(ui, name, "Without opening this window.", |ui| {
            theme::switch(ui, &mut on, name);
        });
        if on != self.starts_with_windows {
            let is_real = self.desk.is_some();
            if !is_real || system::start_with_windows(on).is_ok() {
                self.starts_with_windows = on;
            }
        }
    }

    /// The download, or something to try QuickLingo out.
    fn state(&mut self, ui: &mut Ui) {
        let all = self.kit.megabytes();
        match &self.stage {
            Stage::Missing(error) => {
                let text = format!(
                    "QuickLingo reads and translates on this computer. What it needs for that is \
                     downloaded once, {} GB. After that, it works without internet, and nothing \
                     you read is ever sent anywhere.",
                    gigabytes(self.kit.missing_megabytes())
                );
                ui.label(theme::soft(text));
                if let Some(error) = error {
                    ui.label(theme::alert(error));
                }
                ui.add_space(6.0);
                let again = error.is_some();
                let button = if again {
                    "Go on with the download"
                } else {
                    "Download"
                };
                if theme::main_button(ui, button).clicked() {
                    // The suggestion may change later, but what is downloaded stays.
                    self.save();
                    self.stage = Stage::Downloading(self.kit.download());
                }
            }
            Stage::Downloading(download) => {
                let have = download.megabytes();
                ui.label(theme::soft(format!(
                    "{} of {} GB. You can close this window in the meantime.",
                    gigabytes(have),
                    gigabytes(all)
                )));
                ui.add_space(4.0);
                theme::progress(ui, have as f32 / all.max(1) as f32);
                ui.add_space(6.0);
                if theme::button(ui, "Stop").clicked() {
                    self.stage = Stage::Missing(None);
                }
            }
            Stage::Failed(error) => {
                ui.label(theme::alert(error));
                ui.add_space(4.0);
                if theme::button(ui, "Try again").clicked() {
                    self.load();
                }
            }
            Stage::Loading(_) | Stage::Ready => self.samples(ui),
        }
    }

    fn samples(&self, ui: &mut Ui) {
        ui.label(theme::soft("Try it here:"));
        ui.spacing_mut().item_spacing.y = 9.0;
        let own = self.settings.language.code();
        for (_, text) in SAMPLES.iter().filter(|(code, _)| *code != own).take(2) {
            let text = RichText::new(*text).size(16.0).color(theme::INK);
            ui.add(egui::Label::new(text).wrap());
        }
    }

    fn foot(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::soft("Closing the window keeps QuickLingo running."));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::button(ui, "Quit").clicked() && self.desk.is_some() {
                    self.quit();
                }
            });
        });
    }
}

fn gigabytes(megabytes: u64) -> String {
    format!("{:.1}", megabytes as f64 / 1000.0)
}

/// The number that Windows has for a key, if it can be used.
fn number_of(key: Key) -> Option<u16> {
    let name = key.name();
    let mut letters = name.chars();
    match (letters.next()?, letters.as_str()) {
        (letter @ ('A'..='Z' | '0'..='9'), "") => Some(letter as u16),
        ('F', number) => {
            let number = number.parse::<u16>().ok()?;
            (1..=24).contains(&number).then_some(0x6F + number)
        }
        _ => None,
    }
}

impl eframe::App for QuickLingo {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if ui.input(|i| i.viewport().close_requested()) {
            // The icon beside the clock opens it again.
            ui.send_viewport_cmd(ViewportCommand::CancelClose);
            ui.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        self.draw(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_numbers_of_windows() {
        assert_eq!(number_of(Key::Q), Some(0x51));
        assert_eq!(number_of(Key::Num1), Some(0x31));
        assert_eq!(number_of(Key::F9), Some(0x78));
        assert_eq!(number_of(Key::Space), None);
    }
}
