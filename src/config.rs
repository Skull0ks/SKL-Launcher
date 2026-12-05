use crate::i18n::Lang;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use sysinfo::System;

pub const APP_NAME: &str = "SKL Launcher";
pub const APP_VER: &str = "1.0.5";
pub const SHARED_DIRS: &[&str] = &["mods", "resourcepacks", "shaderpacks"];

#[cfg(target_os = "windows")]
pub const IS_WIN: bool = true;
#[cfg(not(target_os = "windows"))]
pub const IS_WIN: bool = false;

#[cfg(target_os = "windows")]
pub const OS_NAME: &str = "windows";
#[cfg(not(target_os = "windows"))]
pub const OS_NAME: &str = "linux";

pub fn is_arm() -> bool {
    matches!(std::env::consts::ARCH, "aarch64" | "arm64")
}

pub fn is_x86_32() -> bool {
    matches!(std::env::consts::ARCH, "x86")
}

#[derive(Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub versions: PathBuf,
    pub libs: PathBuf,
    pub assets: PathBuf,
    pub runtime: PathBuf,
    pub instances: PathBuf,
    pub cache: PathBuf,
    pub config: PathBuf,
}

impl Paths {
    pub fn init() -> Self {
        let base = if cfg!(target_os = "windows") {
            dirs::data_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."))
        } else {
            dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
        };
        let root = base.join(".skl-launcher");
        let paths = Self {
            versions: root.join("versions"),
            libs: root.join("libraries"),
            assets: root.join("assets"),
            runtime: root.join("runtime"),
            instances: root.join("instances"),
            cache: root.join("cache"),
            config: root.join("config.json"),
            root,
        };
        let _ = fs::create_dir_all(&paths.versions);
        let _ = fs::create_dir_all(&paths.libs);
        let _ = fs::create_dir_all(&paths.assets);
        let _ = fs::create_dir_all(&paths.runtime);
        let _ = fs::create_dir_all(&paths.instances);
        let _ = fs::create_dir_all(&paths.cache);
        for d in SHARED_DIRS {
            let _ = fs::create_dir_all(paths.root.join(d));
        }
        paths
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub lang: Option<String>,
    pub nick: String,
    pub loader: String,
    pub snap: bool,
    pub version: String,
    pub ram: u32,
    pub close_on_launch: bool,
    pub anim: bool,
    pub shared_folders: bool,
    pub custom_background: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: None,
            nick: "Player".to_string(),
            loader: "Vanilla".to_string(),
            snap: false,
            version: String::new(),
            ram: 2048,
            close_on_launch: true,
            anim: true,
            shared_folders: true,
            custom_background: None,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

pub fn initial_lang(cfg: &Config, root: &Path) -> (Lang, bool) {
    if let Some(ref l) = cfg.lang {
        if let Some(parsed) = Lang::from_str(l) {
            return (parsed, false);
        }
    }
    if let Ok(s) = fs::read_to_string(root.join("lang.txt")) {
        if let Some(parsed) = Lang::from_str(&s) {
            return (parsed, false);
        }
    }
    (Lang::En, IS_WIN)
}

pub fn total_ram_mb() -> u64 {
    let mut sys = System::new();
    sys.refresh_memory();
    let total = sys.total_memory() / (1024 * 1024);
    if total > 0 {
        total
    } else {
        16384
    }
}

pub fn open_path(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}
