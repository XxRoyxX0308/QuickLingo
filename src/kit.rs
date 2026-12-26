//! Downloads what QuickLingo needs, once: the models that read text, the model that translates,
//! and the program that runs it.

use crate::Result;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A file to download. Exact versions with checksums, so nothing else can ever be run or loaded.
#[derive(Clone, Copy)]
pub struct Item {
    pub url: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub contents: Option<Contents>,
}

/// What to take out of an archive.
#[derive(Clone, Copy)]
pub struct Contents {
    pub is_wanted: fn(&str) -> bool,
    /// Taken out last. Once it is there, everything is.
    pub last: &'static str,
}

impl Item {
    /// The file that is there once this is installed.
    fn result(&self) -> &'static str {
        self.contents.map_or(self.file, |contents| contents.last)
    }
}

/// Bytes that are loaded without asking first.
const LITTLE: u64 = 50_000_000;

/// Files that are kept together in one folder.
#[derive(Clone)]
pub struct Kit {
    pub folder: PathBuf,
    pub items: Vec<Item>,
}

/// A download in the background. Dropping it stops it. The next one goes on where it stopped.
pub struct Download {
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    loaded: AtomicU64,
    stop: AtomicBool,
    outcome: Mutex<Option<Result<()>>>,
}

impl Download {
    pub fn megabytes(&self) -> u64 {
        self.shared.loaded.load(Relaxed) / 1_000_000
    }

    /// Available once, when it is over.
    pub fn outcome(&self) -> Option<Result<()>> {
        self.shared.outcome.lock().unwrap().take()
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
    }
}

impl Kit {
    pub fn is_installed(&self) -> bool {
        self.missing() == 0
    }

    /// Whether at most a few small files are missing, such as after an update of QuickLingo.
    pub fn is_nearly_installed(&self) -> bool {
        self.missing() < LITTLE
    }

    pub fn missing_megabytes(&self) -> u64 {
        self.missing() / 1_000_000
    }

    /// Bytes that are still to be downloaded.
    fn missing(&self) -> u64 {
        let is_missing = |item: &&Item| !self.folder.join(item.result()).is_file();
        let missing = self.items.iter().filter(is_missing);
        missing.map(|item| item.size).sum()
    }

    pub fn megabytes(&self) -> u64 {
        self.items.iter().map(|item| item.size).sum::<u64>() / 1_000_000
    }

    /// Loads what is missing, and waits for it.
    pub fn complete(&self) -> Result<()> {
        self.install(&Shared::default())
    }

    /// Loads everything that is missing in the background, one file after the other.
    pub fn download(&self) -> Download {
        let shared = Arc::<Shared>::default();
        let (kit, own) = (self.clone(), shared.clone());
        std::thread::spawn(move || {
            let outcome = kit.install(&own);
            *own.outcome.lock().unwrap() = Some(outcome);
        });
        Download { shared }
    }

    fn install(&self, shared: &Shared) -> Result<()> {
        std::fs::create_dir_all(&self.folder).map_err(cannot_save)?;
        let mut before = 0;
        for item in &self.items {
            let report = |bytes| shared.loaded.store(before + bytes, Relaxed);
            if !self.folder.join(item.result()).is_file() {
                self.fetch(item, shared, &report)?;
                if let Some(contents) = item.contents {
                    let archive = self.folder.join(item.file);
                    unpack(&archive, contents).map_err(cannot_save)?;
                }
            }
            report(item.size);
            before += item.size;
        }
        Ok(())
    }

    /// Tries a few times, since a big download can be interrupted.
    fn fetch(&self, item: &Item, shared: &Shared, report: &dyn Fn(u64)) -> Result<()> {
        let mut tries = 0;
        loop {
            let outcome = self.fetch_once(item, shared, report);
            tries += 1;
            if outcome.is_ok() || tries == 4 || shared.stop.load(Relaxed) {
                return outcome;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    /// Continues where an earlier try stopped, and checks the result.
    fn fetch_once(&self, item: &Item, shared: &Shared, report: &dyn Fn(u64)) -> Result<()> {
        let part = self.folder.join(format!("{}.part", item.file));
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&part);
        let mut file = file.map_err(cannot_save)?;
        let mut buffer = vec![0; 1 << 18];
        let mut hash = Sha256::new();
        let mut have = 0u64;
        loop {
            let count = file.read(&mut buffer).map_err(cannot_save)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
            have += count as u64;
        }

        if have < item.size {
            let mut request = agent().get(item.url);
            if have > 0 {
                request = request.header("Range", format!("bytes={have}-"));
            }
            let response = request.call().map_err(cannot_load)?;
            if have > 0 && response.status().as_u16() != 206 {
                // The server sends everything again.
                file.set_len(0).map_err(cannot_save)?;
                file.rewind().map_err(cannot_save)?;
                hash = Sha256::new();
                have = 0;
            }
            let mut body = response.into_body().into_reader();
            loop {
                if shared.stop.load(Relaxed) {
                    return Err("The download was stopped.".to_owned());
                }
                let count = body.read(&mut buffer).map_err(cannot_load)?;
                if count == 0 {
                    break;
                }
                file.write_all(&buffer[..count]).map_err(cannot_save)?;
                hash.update(&buffer[..count]);
                have += count as u64;
                report(have);
            }
        }
        drop(file);
        if have < item.size {
            return Err(cannot_load("the connection was lost"));
        }
        let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if sum != item.sha256 {
            let _ = std::fs::remove_file(&part);
            return Err(cannot_load("a file arrived damaged"));
        }
        std::fs::rename(&part, self.folder.join(item.file)).map_err(cannot_save)
    }
}

fn cannot_load(error: impl std::fmt::Display) -> String {
    format!("The download did not work: {error}.")
}

fn cannot_save(error: impl std::fmt::Display) -> String {
    format!("Could not save the download: {error}.")
}

/// Uses the certificates of Windows.
pub fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .new_agent()
}

/// Takes only what is needed out of an archive, and deletes it.
fn unpack(archive: &Path, contents: Contents) -> std::io::Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    let names = zip.file_names().filter_map(|name| name.ok());
    let mut names: Vec<String> = names.map(|name| name.into_owned()).collect();
    names.sort_by_key(|name| name.ends_with(contents.last));
    for name in names {
        let file = Path::new(&name).file_name().and_then(|file| file.to_str());
        let Some(file) = file.filter(|file| (contents.is_wanted)(file)) else {
            continue;
        };
        // Under its real name only when complete.
        let part = archive.with_file_name(format!("{file}.part"));
        std::io::copy(&mut zip.by_name(&name)?, &mut File::create(&part)?)?;
        std::fs::rename(&part, archive.with_file_name(file))?;
    }
    drop(zip);
    std::fs::remove_file(archive)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAMAGED: Item = Item {
        url: "https://example.com/",
        file: "model.bin",
        size: 100_000,
        sha256: "0000",
        contents: None,
    };

    #[test]
    fn an_update_only_misses_a_little() {
        let items = vec![
            Item {
                file: "new.dll",
                size: 3_000_000,
                ..DAMAGED
            },
            Item {
                size: 5_000_000_000,
                ..DAMAGED
            },
        ];
        let folder = std::env::temp_dir().join(format!("quicklingo-update-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let kit = Kit {
            folder: folder.clone(),
            items,
        };
        assert!(!kit.is_nearly_installed());
        std::fs::write(folder.join("model.bin"), "").unwrap();
        assert!(kit.is_nearly_installed() && !kit.is_installed());
        std::fs::write(folder.join("new.dll"), "").unwrap();
        assert!(kit.is_installed());
        // Then there is nothing left to do.
        kit.complete().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn damaged_downloads_are_thrown_away() {
        let folder = std::env::temp_dir().join(format!("quicklingo-kit-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let part = folder.join("model.bin.part");
        std::fs::write(&part, vec![7; DAMAGED.size as usize]).unwrap();
        let kit = Kit {
            folder: folder.clone(),
            items: vec![DAMAGED],
        };
        assert!(!kit.is_installed());
        let outcome = kit.fetch_once(&DAMAGED, &Shared::default(), &|_| {});
        assert!(outcome.unwrap_err().contains("damaged"));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        std::fs::remove_dir(&folder).unwrap();
    }
}
