//! Translates with a language model that runs on this computer.
//!
//! The model is run by the free program llama.cpp, which is started in the background and
//! answers on a private port. After a while without questions, it lets go of the memory.

use crate::Result;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::ops::Range;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Names of the files.
pub const PROGRAM: &str = "llama-server.exe";
pub const MODEL: &str = "translate.gguf";

/// Seconds without a question after which the memory is given back.
const REST_AFTER: u64 = 900;
/// Answers that are kept, for words that are looked at again.
const KEPT: usize = 200;

const INCOMPLETE: &str = "A file of the translator is missing. Delete the folder QuickLingo in \
                          %LOCALAPPDATA%, and start QuickLingo again to download it.";

/// Tells a running question that nobody needs the answer any more.
#[derive(Default)]
pub struct Stop(AtomicBool);

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Relaxed)
    }
}

pub struct Translator {
    folder: PathBuf,
    server: Mutex<Option<Server>>,
    /// Questions with their answers, oldest first.
    known: Mutex<Vec<(String, String)>>,
    /// When the last question was answered.
    last: Mutex<Option<Instant>>,
}

impl Translator {
    /// The folder is the one with the program and the model.
    pub fn new(folder: PathBuf) -> Translator {
        Translator {
            folder,
            server: Mutex::default(),
            known: Mutex::default(),
            last: Mutex::default(),
        }
    }

    /// Starts the program if it does not run, and waits until it is ready. The first questions
    /// after that take many seconds, so this asks some that are like the real ones.
    pub fn start(&self) -> Result<()> {
        let stop = Stop::default();
        for count in [1, 4] {
            let text = "The river had been rising for three days when they walked to the bank. ";
            let text = text.repeat(count);
            self.explain(&text, 4..9, "", "French", &stop, |_| ())?;
            self.translate(&text, "", "French", &stop, |_| ())?;
        }
        Ok(())
    }

    /// Whether the next answer takes a few seconds, because the model has to be loaded first.
    pub fn is_resting(&self) -> bool {
        let last = *self.last.lock().unwrap();
        last.is_none_or(|last| last.elapsed() > Duration::from_secs(REST_AFTER))
    }

    fn address(&self) -> Result<Address> {
        // Whoever comes second waits here until the first one has started it.
        let mut server = self.server.lock().unwrap();
        if let Some(server) = server.as_mut()
            && server.runs()
        {
            return Ok(server.address.clone());
        }
        // The old one has to be gone before a new one can take its memory.
        *server = None;
        let new = Server::start(&self.folder)?;
        Ok(server.insert(new).address.clone())
    }

    /// What a word means where it stands. `text` is everything around it, `word` the bytes of the
    /// word in there, and `nearby` other text on the screen, or empty.
    pub fn explain(
        &self,
        text: &str,
        word: Range<usize>,
        nearby: &str,
        language: &str,
        stop: &Stop,
        mut on_text: impl FnMut(&str),
    ) -> Result<String> {
        let (before, word, after) = (&text[..word.start], &text[word.clone()], &text[word.end..]);
        let nearby = if nearby.is_empty() {
            String::new()
        } else {
            format!("Other text nearby:\n{nearby}\n\n")
        };
        let question = format!(
            "You are a dictionary for people who read foreign languages. The reader points at one \
             word, which is marked with ** in the text. Give its meaning in this text, in \
             {language}, the way a dictionary would: one or two short equivalents, no sentence. \
             If the word belongs to an idiom or a phrasal verb, even if its parts are apart, give \
             the meaning of the whole idiom instead.\n\n\
             {nearby}Text:\n{before}**{word}**{after}\n\nMeaning of \"{word}\" here:"
        );
        // Several meanings can come in lines of their own.
        let one_line = |text: &str| {
            let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
            lines.collect::<Vec<_>>().join(" / ")
        };
        self.ask(question, 48, stop, |text| on_text(&one_line(text)))
            .map(|text| one_line(&text))
    }

    /// Translates a passage. `context` is text around it, or empty.
    pub fn translate(
        &self,
        text: &str,
        context: &str,
        language: &str,
        stop: &Stop,
        on_text: impl FnMut(&str),
    ) -> Result<String> {
        // The words that the model has been trained with.
        let question = if context.is_empty() {
            format!(
                "Translate the following text into {language}. Note that you should only output \
                 the translated result without any additional explanation:\n\n{text}"
            )
        } else {
            format!(
                "[Background Information]\n{context}\n\nPlease translate the following text into \
                 {language}, taking the provided background information into consideration. Only \
                 output the translated result without any additional explanation.\n\n\
                 [Source Text]\n{text}"
            )
        };
        self.ask(question, 1500, stop, on_text)
    }

    /// `on_text` gets the whole answer so far, every time it grows.
    fn ask(
        &self,
        question: String,
        longest: u32,
        stop: &Stop,
        mut on_text: impl FnMut(&str),
    ) -> Result<String> {
        let known = self.known.lock().unwrap();
        if let Some((_, answer)) = known.iter().find(|(known, _)| *known == question) {
            on_text(answer);
            return Ok(answer.clone());
        }
        drop(known);
        let answer = self
            .address()?
            .ask(&question, longest, stop, &mut on_text)?;
        *self.last.lock().unwrap() = Some(Instant::now());
        if !stop.is_stopped() {
            let mut known = self.known.lock().unwrap();
            if known.len() == KEPT {
                known.remove(0);
            }
            known.push((question, answer.clone()));
        }
        Ok(answer)
    }
}

/// Where the program listens, and the password for it. Without the password, other programs on
/// the computer could use it too.
#[derive(Clone)]
struct Address {
    port: u16,
    key: String,
    agent: ureq::Agent,
}

impl Address {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn is_ready(&self) -> bool {
        self.agent.get(self.url("/health")).call().is_ok()
    }

    fn ask(
        &self,
        question: &str,
        longest: u32,
        stop: &Stop,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<String> {
        let failed = |error: &dyn std::fmt::Display| format!("The translator failed: {error}.");
        let body = json!({
            "messages": [{ "role": "user", "content": question }],
            "temperature": 0,
            "repeat_penalty": 1.05,
            "max_tokens": longest,
            "stream": true,
        });
        let request = self
            .agent
            .post(self.url("/v1/chat/completions"))
            .header("Authorization", format!("Bearer {}", self.key))
            .header("Content-Type", "application/json");
        let response = request.send(body.to_string()).map_err(|e| failed(&e))?;
        let mut answer = String::new();
        // The answer arrives in lines such as: data: {"choices":[{"delta":{"content":"Hi"}}]}
        for line in BufReader::new(response.into_body().into_reader()).lines() {
            // Hanging up in the middle also stops the model.
            if stop.is_stopped() {
                break;
            }
            let line = line.map_err(|e| failed(&e))?;
            let Some(data) = line.strip_prefix("data: ") else {
                continue;
            };
            let Ok(data) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            if let Some(error) = data["error"]["message"].as_str() {
                return Err(failed(&error));
            }
            if let Some(text) = data["choices"][0]["delta"]["content"].as_str() {
                answer.push_str(text);
                on_text(answer.trim());
            }
        }
        Ok(answer.trim().to_owned())
    }
}

/// The running program. It ends together with QuickLingo, even if that crashes.
struct Server {
    process: Child,
    job: HANDLE,
    address: Address,
}

// Windows does not care which thread uses the job.
unsafe impl Send for Server {}

impl Server {
    fn start(folder: &std::path::Path) -> Result<Server> {
        let failed =
            |error: &dyn std::fmt::Display| format!("The translator does not start: {error}.");
        // Lets Windows choose a port that is free.
        let port = TcpListener::bind("127.0.0.1:0").and_then(|listener| listener.local_addr());
        let port = port.map_err(|e| failed(&e))?.port();
        let seed = std::hash::RandomState::new();
        let key = std::hash::BuildHasher::hash_one(&seed, port);
        let key = format!("{key:016x}");
        // The program inherits this. Otherwise Windows opens a window of its own if a library is
        // missing, and the program waits until someone closes it.
        unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
        let process = Command::new(folder.join(PROGRAM))
            .current_dir(folder)
            .args(["--model", MODEL, "--host", "127.0.0.1"])
            .args(["--port", &port.to_string(), "--api-key", &key])
            // Two questions at once, so that a new one does not wait for one that is given up.
            .args(["--parallel", "2", "--ctx-size", "8192"])
            .args(["--reasoning", "off", "--no-ui"])
            .args(["--sleep-idle-seconds", &REST_AFTER.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn();
        let mut process = process.map_err(|e| failed(&e))?;
        let job = match end_together(&process) {
            Ok(job) => job,
            Err(error) => {
                let _ = process.kill();
                return Err(failed(&error));
            }
        };
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(5)))
            .build()
            .new_agent();
        let mut server = Server {
            process,
            job,
            address: Address { port, key, agent },
        };
        let start = Instant::now();
        while !server.address.is_ready() {
            if let Ok(Some(status)) = server.process.try_wait() {
                // The code for "a library is missing".
                if status.code() == Some(0xC000_0135_u32 as i32) {
                    return Err(INCOMPLETE.to_owned());
                }
                return Err(failed(&status));
            }
            if start.elapsed() > Duration::from_secs(120) {
                return Err(failed(&"it takes too long"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(server)
    }

    fn runs(&mut self) -> bool {
        matches!(self.process.try_wait(), Ok(None))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = unsafe { CloseHandle(self.job) };
    }
}

/// Makes Windows end the program as soon as QuickLingo is gone.
fn end_together(process: &Child) -> windows::core::Result<HANDLE> {
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        AssignProcessToJobObject(job, HANDLE(process.as_raw_handle()))?;
        Ok(job)
    }
}
