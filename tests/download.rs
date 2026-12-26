//! Downloads everything but the big models, and checks that the models are still there. This needs
//! internet, and so it only runs when asked for:
//!
//!     cargo test --release --test download -- --ignored --nocapture

use quicklingo::kit::{Kit, agent};
use quicklingo::model::Model;
use quicklingo::ocr::Ocr;
use quicklingo::tools::kit;
use quicklingo::translator::PROGRAM;
use std::process::Command;
use std::time::{Duration, Instant};

#[test]
#[ignore = "downloads 87 MB"]
fn everything_can_be_downloaded() {
    let name = format!("quicklingo-download-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    for model in Model::ALL {
        let item = kit(folder.clone(), model).items.pop().unwrap();
        assert_eq!(item.file, model.file());
        let head = agent().head(item.url).call().unwrap();
        let size = head.headers()["content-length"].to_str().unwrap();
        assert_eq!(size, item.size.to_string());
    }

    let all = kit(folder.clone(), Model::Light);
    let mut items = all.items.clone();
    items.pop();
    let kit = Kit {
        folder: folder.clone(),
        items,
    };
    let (download, start) = (kit.download(), Instant::now());
    let outcome = loop {
        if let Some(outcome) = download.outcome() {
            break outcome;
        }
        assert!(start.elapsed() < Duration::from_secs(1200));
        std::thread::sleep(Duration::from_millis(50));
    };
    outcome.unwrap();
    println!("{} MB after {:?}", download.megabytes(), start.elapsed());
    assert!(kit.is_installed() && !all.is_installed());
    assert_eq!(download.megabytes(), kit.megabytes());

    // What was downloaded also works, and nothing is left over.
    Ocr::load(&folder).unwrap();
    let version = Command::new(folder.join(PROGRAM)).arg("--version").output();
    assert!(version.unwrap().status.success());
    // The runtime of Microsoft has to be there too, for computers without it.
    for library in ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"] {
        assert!(folder.join(library).is_file(), "{library}");
    }
    let files = std::fs::read_dir(&folder).unwrap();
    let mut names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    assert!(names.all(|name| !name.ends_with(".part") && !name.ends_with(".zip")));
    std::fs::remove_dir_all(folder).unwrap();
}
