use crate::i18n::{self, Lang};
use crate::UserEvent;
use reqwest::blocking::Client;
use sha1::{Digest, Sha1};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc::Sender, Mutex};
use std::time::{Duration, Instant};
use winit::event_loop::EventLoopProxy;

pub const USER_AGENT: &str = "SKL-Launcher/1.0.4";

#[derive(Debug, Clone)]
pub struct VersionEntry {
    pub id: String,
    pub vtype: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct OptiFineEntry {
    pub opt_type: String,
    pub patch: String,
}

pub enum UiEvent {
    Status(String),
    Log(String),
    Progress(u64, u64),
    ManifestLoaded(Vec<VersionEntry>),
    ForgeLoaded(
        std::collections::HashMap<String, Vec<String>>,
        std::collections::HashMap<String, String>,
    ),
    FabricLoaded(std::collections::HashSet<String>, Vec<String>),
    OptiFineLoaded(std::collections::HashMap<String, Vec<OptiFineEntry>>),
    HideWindow,
    ShowWindow,
    Finished,
    UpdateAvailable(String),
    AutoUpdateProgress(String),
    AutoUpdateDone,
    AutoUpdateError(String),
}

#[derive(Clone)]
pub struct Reporter {
    tx: Sender<UiEvent>,
    ctx: egui::Context,
    window_proxy: Option<EventLoopProxy<UserEvent>>,
}

impl Reporter {
    pub fn new(tx: Sender<UiEvent>, ctx: egui::Context) -> Self {
        Self {
            tx,
            ctx,
            window_proxy: None,
        }
    }

    pub fn with_window_proxy(mut self, proxy: EventLoopProxy<UserEvent>) -> Self {
        self.window_proxy = Some(proxy);
        self
    }

    pub fn send(&self, ev: UiEvent) {
        let _ = self.tx.send(ev);
        self.ctx.request_repaint();
    }

    /// Показывает/скрывает окно лаунчера напрямую через event loop.
    /// Нужно потому, что скрытое окно не получает RedrawRequested,
    /// и обычные UiEvent не успевают обрабатываться.
    pub fn set_window_visible(&self, visible: bool) {
        if let Some(proxy) = &self.window_proxy {
            let _ = proxy.send_event(UserEvent::SetWindowVisible(visible));
        } else {
            let _ = self.tx.send(if visible {
                UiEvent::ShowWindow
            } else {
                UiEvent::HideWindow
            });
            self.ctx.request_repaint();
        }
    }

    pub fn status(&self, s: impl Into<String>) {
        self.send(UiEvent::Status(s.into()));
    }

    pub fn log(&self, s: impl Into<String>) {
        self.send(UiEvent::Log(s.into()));
    }

    pub fn progress(&self, done: u64, total: u64) {
        self.send(UiEvent::Progress(done, total));
    }
}

pub fn make_client(timeout_secs: u64) -> Client {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .expect("Failed to build HTTP client")
}

pub fn http_get(client: &Client, url: &str, tries: usize) -> Result<Vec<u8>, String> {
    let mut last_err = String::new();
    for _ in 0..tries {
        match client.get(url).send() {
            Ok(resp) => {
                if resp.status().is_success() {
                    match resp.bytes() {
                        Ok(b) => return Ok(b.to_vec()),
                        Err(e) => last_err = e.to_string(),
                    }
                } else {
                    last_err = format!("HTTP {}", resp.status());
                }
            }
            Err(e) => last_err = e.to_string(),
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(last_err)
}

pub fn get_json<T: serde::de::DeserializeOwned>(client: &Client, url: &str) -> Result<T, String> {
    let bytes = http_get(client, url, 3)?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

pub fn sha1_of(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let res = hasher.finalize();
    Ok(res.iter().map(|b| format!("{:02x}", b)).collect())
}

pub fn download(
    client: &Client,
    url: &str,
    path: &Path,
    sha1: Option<&str>,
    size: Option<u64>,
    tries: usize,
) -> Result<(), String> {
    if path.exists() {
        if let Some(expected_size) = size {
            if fs::metadata(path).map(|m| m.len()).ok() == Some(expected_size) {
                return Ok(());
            }
        } else if let Some(expected_sha1) = sha1 {
            if sha1_of(path).ok().as_deref() == Some(expected_sha1) {
                return Ok(());
            }
        } else {
            return Ok(());
        }
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = PathBuf::from(format!("{}.part", path.display()));
    let mut last_err = String::new();
    for _ in 0..tries {
        let attempt = (|| -> Result<(), String> {
            let mut resp = client.get(url).send().map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            let mut f = File::create(&tmp).map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 1 << 18];
            loop {
                let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            }
            f.flush().map_err(|e| e.to_string())?;
            drop(f);
            fs::rename(&tmp, path).map_err(|e| e.to_string())?;
            Ok(())
        })();
        match attempt {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e;
                let _ = fs::remove_file(&tmp);
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
    Err(last_err)
}

pub fn download_progress(
    urls: &[String],
    path: &Path,
    rep: &Reporter,
    major: u32,
    lang: Lang,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let client = make_client(20);
    let tmp = PathBuf::from(format!("{}.part", path.display()));
    let mut last_err = String::new();

    for url in urls {
        for _attempt in 0..2 {
            let res = (|| -> Result<(), String> {
                let mut resp = client.get(url).send().map_err(|e| e.to_string())?;
                if !resp.status().is_success() {
                    return Err(format!("HTTP {}", resp.status()));
                }
                let total = resp.content_length().unwrap_or(0);
                let mut f = File::create(&tmp).map_err(|e| e.to_string())?;
                let mut done: u64 = 0;
                let t0 = Instant::now();
                let mut ui_last = Instant::now();
                let mut buf = vec![0u8; 1 << 16];
                loop {
                    let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    done += n as u64;
                    let now = Instant::now();
                    if now.duration_since(ui_last).as_secs_f64() > 0.25 {
                        ui_last = now;
                        let elapsed = now.duration_since(t0).as_secs_f64().max(0.1);
                        let speed = (done as f64) / elapsed / 1_048_576.0;
                        if total > 0 {
                            rep.progress(done, total);
                            rep.status(i18n::tr_dl_java_pct(
                                lang,
                                major,
                                done * 100 / total,
                                done as f64 / 1_048_576.0,
                                total as f64 / 1_048_576.0,
                                speed,
                            ));
                        } else {
                            rep.status(i18n::tr_dl_java_mb(
                                lang,
                                major,
                                done as f64 / 1_048_576.0,
                                speed,
                            ));
                        }
                    }
                }
                if total > 0 && done < total {
                    return Err("incomplete download".to_string());
                }
                f.flush().map_err(|e| e.to_string())?;
                drop(f);
                fs::rename(&tmp, path).map_err(|e| e.to_string())?;
                rep.progress(0, 1);
                Ok(())
            })();
            match res {
                Ok(()) => return Ok(()),
                Err(e) => {
                    last_err = e;
                    let _ = fs::remove_file(&tmp);
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
        let host = url.split('/').nth(2).unwrap_or(url);
        rep.log(i18n::tr_java_mirror(lang, host));
    }
    Err(last_err)
}

pub struct DownloadJob {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub optional: bool,
}

pub fn run_jobs(
    client: &Client,
    jobs: Vec<DownloadJob>,
    rep: &Reporter,
    label: &str,
    lang: Lang,
) -> Result<(), String> {
    let jobs: Vec<DownloadJob> = jobs.into_iter().filter(|j| !j.url.is_empty()).collect();
    let total = jobs.len();
    if total == 0 {
        return Ok(());
    }
    rep.status(label);
    let done = AtomicUsize::new(0);
    let queue = Mutex::new(jobs);
    let err_slot: Mutex<Option<String>> = Mutex::new(None);

    let workers = 16.min(total);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                if err_slot.lock().unwrap().is_some() {
                    break;
                }
                let job = {
                    let mut q = queue.lock().unwrap();
                    q.pop()
                };
                let Some(job) = job else { break };
                if let Err(e) = download(
                    client,
                    &job.url,
                    &job.path,
                    job.sha1.as_deref(),
                    job.size,
                    3,
                ) {
                    if !job.optional {
                        let mut es = err_slot.lock().unwrap();
                        if es.is_none() {
                            *es = Some(e);
                        }
                        break;
                    } else {
                        let fname = job
                            .path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file");
                        rep.log(i18n::tr_skipped(lang, fname, &e));
                    }
                }
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                rep.progress(d as u64, total as u64);
            });
        }
    });

    rep.progress(0, 1);
    if let Some(e) = err_slot.into_inner().unwrap() {
        return Err(e);
    }
    Ok(())
}
