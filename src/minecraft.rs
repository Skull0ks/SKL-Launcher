use crate::config::{is_arm, is_x86_32, Paths, APP_VER, IS_WIN, OS_NAME, SHARED_DIRS};
use crate::i18n::{self, Lang};
use crate::net::{
    download, download_progress, get_json, http_get, make_client, run_jobs, DownloadJob,
    OptiFineEntry, Reporter, UiEvent, VersionEntry,
};
use md5::{Digest as Md5Digest, Md5};
use regex::Regex;
use reqwest::blocking::Client;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use uuid::Builder as UuidBuilder;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const FORGE_META: &str =
    "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
pub const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
pub const FORGE_PROMOS: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2/versions";
pub const OPTIFINE_LIST: &str = "https://bmclapi2.bangbang93.com/optifine/versionList";

const OFFLINE_API: &[&str] = &[
    "-Dminecraft.api.auth.host=https://nope.invalid",
    "-Dminecraft.api.account.host=https://nope.invalid",
    "-Dminecraft.api.session.host=https://nope.invalid",
    "-Dminecraft.api.services.host=https://nope.invalid",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loader {
    Vanilla,
    Forge,
    Fabric,
    OptiFine,
}

impl Loader {
    pub const ALL: [Loader; 4] = [
        Loader::Vanilla,
        Loader::Forge,
        Loader::Fabric,
        Loader::OptiFine,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Loader::Vanilla => "Vanilla",
            Loader::Forge => "Forge",
            Loader::Fabric => "Fabric",
            Loader::OptiFine => "OptiFine",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "Forge" => Loader::Forge,
            "Fabric" => Loader::Fabric,
            "OptiFine" => Loader::OptiFine,
            _ => Loader::Vanilla,
        }
    }
}

pub fn maven_path(name: &str) -> String {
    let (base, ext) = match name.split_once('@') {
        Some((n, e)) => (n, e),
        None => (name, "jar"),
    };
    let p: Vec<&str> = base.split(':').collect();
    if p.len() < 3 {
        return String::new();
    }
    let cl = if p.len() > 3 && !p[3].is_empty() {
        format!("-{}", p[3])
    } else {
        String::new()
    };
    format!(
        "{}/{}/{}/{}-{}{}.{}",
        p[0].replace('.', "/"),
        p[1],
        p[2],
        p[1],
        p[2],
        cl,
        ext
    )
}

pub fn lib_key(name: &str) -> String {
    let base = name.split('@').next().unwrap_or(name);
    let p: Vec<&str> = base.split(':').collect();
    if p.len() >= 4 {
        format!("{}:{}:{}", p[0], p[1], p[3])
    } else if p.len() >= 2 {
        format!("{}:{}", p[0], p[1])
    } else {
        base.to_string()
    }
}

pub fn vtuple(v: &str) -> (u32, u32, u32) {
    let head = v
        .split('-')
        .next()
        .unwrap_or("")
        .split('_')
        .next()
        .unwrap_or("");
    let nums: Vec<u32> = head
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .take(3)
        .filter_map(|s| s.parse().ok())
        .collect();
    (
        nums.first().copied().unwrap_or(0),
        nums.get(1).copied().unwrap_or(0),
        nums.get(2).copied().unwrap_or(0),
    )
}

pub fn rule_ok(rules: Option<&Value>) -> bool {
    let Some(arr) = rules.and_then(|v| v.as_array()) else {
        return true;
    };
    if arr.is_empty() {
        return true;
    }
    let mut ok = false;
    for r in arr {
        let mut m = true;
        if let Some(o) = r.get("os").and_then(|v| v.as_object()) {
            if let Some(name) = o.get("name").and_then(|v| v.as_str()) {
                if name != OS_NAME {
                    m = false;
                }
            }
            if let Some(arch) = o.get("arch").and_then(|v| v.as_str()) {
                let arch_ok =
                    (arch == "x86" && is_x86_32()) || (arch == "arm64" && is_arm());
                if !arch_ok {
                    m = false;
                }
            }
        }
        if let Some(f) = r.get("features").and_then(|v| v.as_object()) {
            if f.values().any(|val| val.as_bool() == Some(true)) {
                m = false;
            }
        }
        if m {
            ok = r.get("action").and_then(|v| v.as_str()) == Some("allow");
        }
    }
    ok
}

pub fn offline_uuid(nick: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{}", nick).as_bytes());
    let digest: [u8; 16] = hasher.finalize().into();
    UuidBuilder::from_md5_bytes(digest)
        .into_uuid()
        .hyphenated()
        .to_string()
}

pub fn load_version(versions_dir: &Path, vid: &str) -> Result<Value, String> {
    let p = versions_dir.join(vid).join(format!("{}.json", vid));
    let raw = fs::read_to_string(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
    let mut d: Map<String, Value> =
        serde_json::from_str(&raw).map_err(|e| format!("{}: {}", p.display(), e))?;

    if let Some(parent_id) = d.get("inheritsFrom").and_then(|v| v.as_str()).map(str::to_string) {
        let parent_val = load_version(versions_dir, &parent_id)?;
        let parent = parent_val
            .as_object()
            .ok_or_else(|| "Invalid parent version json".to_string())?;
        let mut m = parent.clone();

        for (k, v) in d.iter() {
            if k == "libraries" {
                let mut libs = v.as_array().cloned().unwrap_or_default();
                if let Some(plibs) = parent.get("libraries").and_then(|x| x.as_array()) {
                    libs.extend(plibs.iter().cloned());
                }
                m.insert("libraries".to_string(), Value::Array(libs));
            } else if k == "arguments" {
                let pa = parent.get("arguments").and_then(|x| x.as_object());
                let ca = v.as_object();
                let mut game = pa
                    .and_then(|o| o.get("game"))
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                if let Some(cg) = ca.and_then(|o| o.get("game")).and_then(|x| x.as_array()) {
                    game.extend(cg.iter().cloned());
                }
                let mut jvm = pa
                    .and_then(|o| o.get("jvm"))
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                if let Some(cj) = ca.and_then(|o| o.get("jvm")).and_then(|x| x.as_array()) {
                    jvm.extend(cj.iter().cloned());
                }
                let mut args_obj = Map::new();
                args_obj.insert("game".to_string(), Value::Array(game));
                args_obj.insert("jvm".to_string(), Value::Array(jvm));
                m.insert("arguments".to_string(), Value::Object(args_obj));
            } else if k != "inheritsFrom" {
                m.insert(k.clone(), v.clone());
            }
        }
        if let Some(root) = parent.get("_root") {
            m.insert("_root".to_string(), root.clone());
        }
        Ok(Value::Object(m))
    } else {
        let id = d
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or(vid)
            .to_string();
        d.insert("_root".to_string(), Value::String(id));
        Ok(Value::Object(d))
    }
}

pub fn collect_args(lst: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(arr) = lst.and_then(|v| v.as_array()) else {
        return out;
    };
    for a in arr {
        if let Some(s) = a.as_str() {
            out.push(s.to_string());
        } else if rule_ok(a.get("rules")) {
            if let Some(val) = a.get("value") {
                if let Some(s) = val.as_str() {
                    out.push(s.to_string());
                } else if let Some(vs) = val.as_array() {
                    for item in vs {
                        if let Some(s) = item.as_str() {
                            out.push(s.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn forge_installed(versions_dir: &Path, fver: &str) -> Option<String> {
    let short = fver.split_once('-').map(|x| x.1).unwrap_or(fver);
    let short_head = short.split('-').next().unwrap_or(short);
    let entries = fs::read_dir(versions_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.to_lowercase().contains("forge")
            && name.contains(short_head)
            && entry.path().join(format!("{}.json", name)).exists()
        {
            return Some(name);
        }
    }
    None
}

pub fn installed_mc_versions(paths: &Paths) -> HashSet<String> {
    let mut out = HashSet::new();
    let Ok(entries) = fs::read_dir(&paths.versions) else {
        return out;
    };
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.path().join(format!("{}.json", name)).exists()
            && entry.path().join(format!("{}.jar", name)).exists()
        {
            out.insert(name);
        }
    }
    out
}

pub fn version_installed(paths: &Paths, mc: &str, loader: Loader, lver: &str) -> bool {
    if mc.is_empty() {
        return false;
    }
    if !paths.versions.join(mc).join(format!("{}.json", mc)).exists()
        || !paths.versions.join(mc).join(format!("{}.jar", mc)).exists()
    {
        return false;
    }
    match loader {
        Loader::Vanilla => true,
        Loader::Forge => {
            if lver.is_empty() {
                return false;
            }
            let fver = format!("{}-{}", mc, lver);
            forge_installed(&paths.versions, &fver)
                .map(|vid| vid.starts_with(&format!("{}-", mc)))
                .unwrap_or(false)
        }
        Loader::Fabric => {
            if lver.is_empty() {
                return false;
            }
            let vid = format!("fabric-loader-{}-{}", lver, mc);
            paths
                .versions
                .join(&vid)
                .join(format!("{}.json", vid))
                .exists()
        }
        Loader::OptiFine => {
            if lver.is_empty() {
                return false;
            }
            let vid = format!("{}-OptiFine_{}", mc, lver);
            paths
                .versions
                .join(&vid)
                .join(format!("{}.json", vid))
                .exists()
        }
    }
}

pub fn fetch_manifest(paths: &Paths, rep: &Reporter) -> Result<(), String> {
    let client = make_client(30);
    let cache = paths.cache.join("manifest.json");
    let raw = match http_get(&client, MANIFEST_URL, 3) {
        Ok(bytes) => {
            let _ = fs::write(&cache, &bytes);
            bytes
        }
        Err(e) => fs::read(&cache).map_err(|_| e)?,
    };
    let val: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let versions = val
        .get("versions")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Invalid manifest JSON".to_string())?;
    let mut out = Vec::with_capacity(versions.len());
    for v in versions {
        if let (Some(id), Some(vtype), Some(url)) = (
            v.get("id").and_then(|x| x.as_str()),
            v.get("type").and_then(|x| x.as_str()),
            v.get("url").and_then(|x| x.as_str()),
        ) {
            out.push(VersionEntry {
                id: id.to_string(),
                vtype: vtype.to_string(),
                url: url.to_string(),
            });
        }
    }
    rep.send(UiEvent::ManifestLoaded(out));
    Ok(())
}

pub fn fetch_forge(rep: &Reporter) -> Result<(), String> {
    let client = make_client(30);
    let xml_bytes = http_get(&client, FORGE_META, 3)?;
    let xml_str = String::from_utf8_lossy(&xml_bytes);
    let doc = roxmltree::Document::parse(&xml_str).map_err(|e| e.to_string())?;
    let mut res: HashMap<String, Vec<String>> = HashMap::new();
    for node in doc.descendants() {
        if node.has_tag_name("version") {
            if let Some(txt) = node.text() {
                let full = txt.trim();
                let mc = full.split('-').next().unwrap_or("");
                if vtuple(mc) >= (1, 7, 10) {
                    res.entry(mc.to_string()).or_default().push(full.to_string());
                }
            }
        }
    }
    let mut rec = HashMap::new();
    if let Ok(promos) = get_json::<Value>(&client, FORGE_PROMOS) {
        if let Some(obj) = promos.get("promos").and_then(|v| v.as_object()) {
            for (k, v) in obj {
                if let Some(mc) = k.strip_suffix("-recommended") {
                    if let Some(val) = v.as_str() {
                        rec.insert(mc.to_string(), val.to_string());
                    }
                }
            }
        }
    }
    rep.send(UiEvent::ForgeLoaded(res, rec));
    Ok(())
}

pub fn fetch_fabric(rep: &Reporter) -> Result<(), String> {
    let client = make_client(30);
    let games: Value = get_json(&client, &format!("{}/game", FABRIC_META))?;
    let loaders: Value = get_json(&client, &format!("{}/loader", FABRIC_META))?;
    let mut game_set = HashSet::new();
    if let Some(arr) = games.as_array() {
        for g in arr {
            if let Some(v) = g.get("version").and_then(|x| x.as_str()) {
                game_set.insert(v.to_string());
            }
        }
    }
    let mut stable = Vec::new();
    let mut all = Vec::new();
    if let Some(arr) = loaders.as_array() {
        for l in arr {
            if let Some(v) = l.get("version").and_then(|x| x.as_str()) {
                all.push(v.to_string());
                if l.get("stable").and_then(|x| x.as_bool()) == Some(true) {
                    stable.push(v.to_string());
                }
            }
        }
    }
    let final_loaders = if stable.is_empty() { all } else { stable };
    rep.send(UiEvent::FabricLoaded(game_set, final_loaders));
    Ok(())
}

pub fn fetch_optifine(rep: &Reporter) -> Result<(), String> {
    let client = make_client(30);
    let lst: Value = get_json(&client, OPTIFINE_LIST)?;
    let mut res: HashMap<String, Vec<OptiFineEntry>> = HashMap::new();
    if let Some(arr) = lst.as_array() {
        for e in arr {
            if let (Some(mc), Some(patch), Some(typ)) = (
                e.get("mcversion").and_then(|x| x.as_str()),
                e.get("patch").and_then(|x| x.as_str()),
                e.get("type").and_then(|x| x.as_str()),
            ) {
                res.entry(mc.to_string()).or_default().push(OptiFineEntry {
                    opt_type: typ.to_string(),
                    patch: patch.to_string(),
                });
            }
        }
    }
    let re = Regex::new(r"([A-Z])(\d+)(?:_pre(\d+))?").unwrap();
    for entries in res.values_mut() {
        entries.sort_by(|a, b| {
            let key = |e: &OptiFineEntry| -> (String, u32, u8, u32) {
                if let Some(c) = re.captures(&e.patch) {
                    let ch = c.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
                    let num: u32 = c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
                    let is_rel: u8 = if c.get(3).is_some() { 0 } else { 1 };
                    let pre: u32 = c.get(3).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
                    (ch, num, is_rel, pre)
                } else {
                    (String::new(), 0, 0, 0)
                }
            };
            key(b).cmp(&key(a))
        });
    }
    rep.send(UiEvent::OptiFineLoaded(res));
    Ok(())
}

fn ensure_vanilla(
    client: &Client,
    paths: &Paths,
    entry: &VersionEntry,
    rep: &Reporter,
    lang: Lang,
) -> Result<Value, String> {
    let mc = &entry.id;
    let vdir = paths.versions.join(mc);
    let jpath = vdir.join(format!("{}.json", mc));
    if !jpath.exists() {
        rep.status(i18n::tr_dl_ver(lang, mc));
        fs::create_dir_all(&vdir).map_err(|e| e.to_string())?;
        let bytes = http_get(client, &entry.url, 3)?;
        fs::write(&jpath, &bytes).map_err(|e| e.to_string())?;
    }
    let raw = fs::read_to_string(&jpath).map_err(|e| e.to_string())?;
    let d: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let c = d
        .get("downloads")
        .and_then(|x| x.get("client"))
        .ok_or_else(|| "Missing client download".to_string())?;
    let url = c
        .get("url")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "Missing client url".to_string())?
        .to_string();
    let sha1 = c.get("sha1").and_then(|x| x.as_str()).map(str::to_string);
    let size = c.get("size").and_then(|x| x.as_u64());
    run_jobs(
        client,
        vec![DownloadJob {
            url,
            path: vdir.join(format!("{}.jar", mc)),
            sha1,
            size,
            optional: false,
        }],
        rep,
        &i18n::tr_dl_mc(lang, mc),
        lang,
    )?;
    Ok(d)
}

fn find_java_exe(dir: &Path) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let exe_name = if IS_WIN { "java.exe" } else { "java" };
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        if let Ok(entries) = fs::read_dir(&cur) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.file_name().and_then(|n| n.to_str()) == Some(exe_name)
                    && cur.file_name().and_then(|n| n.to_str()) == Some("bin")
                {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn ensure_java(paths: &Paths, major: u32, rep: &Reporter, lang: Lang) -> Result<PathBuf, String> {
    let n = [8, 11, 17, 21, 25]
        .into_iter()
        .find(|&x| x >= major)
        .unwrap_or(25);
    let d = paths.runtime.join(format!("java{}", n));
    if let Some(exe) = find_java_exe(&d) {
        return Ok(exe);
    }

    rep.status(i18n::tr_dl_java(lang, n));
    let arch = if is_arm() && !IS_WIN {
        "aarch64"
    } else {
        "x64"
    };
    let (osn, ext) = if IS_WIN {
        ("windows", "zip")
    } else {
        ("linux", "tar.gz")
    };
    let urls = vec![
        format!(
            "https://api.adoptium.net/v3/binary/latest/{}/ga/{}/{}/jre/hotspot/normal/eclipse",
            n, osn, arch
        ),
        format!(
            "https://corretto.aws/downloads/latest/amazon-corretto-{}-{}-{}-jdk.{}",
            n, arch, osn, ext
        ),
    ];
    let z = paths.cache.join(format!("java{}.{}", n, ext));
    let z_part = PathBuf::from(format!("{}.part", z.display()));
    let _ = fs::remove_file(&z);
    let _ = fs::remove_file(&z_part);

    download_progress(&urls, &z, rep, n, lang)?;

    rep.status(i18n::strings(lang).unpack_java);
    if d.is_dir() {
        let _ = fs::remove_dir_all(&d);
    }

    let unpack_res = (|| -> Result<(), String> {
        if IS_WIN {
            let file = File::open(&z).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            archive.extract(&d).map_err(|e| e.to_string())?;
        } else {
            let file = File::open(&z).map_err(|e| e.to_string())?;
            let tar = flate2::read::GzDecoder::new(file);
            let mut archive = tar::Archive::new(tar);
            archive.unpack(&d).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();

    let _ = fs::remove_file(&z);
    if unpack_res.is_err() {
        let _ = fs::remove_dir_all(&d);
        return Err(i18n::strings(lang).java_bad.to_string());
    }

    let exe = find_java_exe(&d).ok_or_else(|| i18n::strings(lang).java_fail.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&exe) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&exe, perms);
        }
    }
    Ok(exe)
}

fn run_proc(cmd: &[String], cwd: &Path, rep: &Reporter) -> Result<i32, String> {
    let mut command = Command::new(&cmd[0]);
    command
        .args(&cmd[1..])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);

    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let rep_err = rep.clone();
    let err_thread = stderr.map(|se| {
        std::thread::spawn(move || {
            let reader = BufReader::new(se);
            for line in reader.lines().map_while(Result::ok) {
                rep_err.log(line);
            }
        })
    });

    if let Some(so) = stdout {
        let reader = BufReader::new(so);
        for line in reader.lines().map_while(Result::ok) {
            rep.log(line);
        }
    }
    if let Some(t) = err_thread {
        let _ = t.join();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or(-1))
}

fn ensure_profiles_file(root: &Path) {
    let p = root.join("launcher_profiles.json");
    if !p.exists() {
        let val = json!({
            "profiles": {},
            "selectedProfile": "",
            "version": 3
        });
        let _ = fs::write(p, serde_json::to_string(&val).unwrap_or_default());
    }
}

fn list_dir_names(dir: &Path) -> HashSet<String> {
    fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect()
}

fn install_forge(
    client: &Client,
    paths: &Paths,
    fver: &str,
    java: &Path,
    rep: &Reporter,
    lang: Lang,
) -> Result<String, String> {
    let path = paths.cache.join(format!("forge-{}-installer.jar", fver));
    rep.status(i18n::strings(lang).forge_dl);
    let url = format!("{}/{}/forge-{}-installer.jar", FORGE_MAVEN, fver, fver);
    download(client, &url, &path, None, None, 3)?;
    ensure_profiles_file(&paths.root);
    let before = list_dir_names(&paths.versions);
    rep.status(i18n::strings(lang).forge_inst);
    let cmd = vec![
        java.to_string_lossy().to_string(),
        "-jar".to_string(),
        path.to_string_lossy().to_string(),
        "--installClient".to_string(),
        paths.root.to_string_lossy().to_string(),
    ];
    let code = run_proc(&cmd, &paths.root, rep)?;
    let after = list_dir_names(&paths.versions);
    let mut new_dirs: Vec<String> = after
        .difference(&before)
        .filter(|x| x.to_lowercase().contains("forge"))
        .cloned()
        .collect();
    if new_dirs.is_empty() {
        let short = fver.split_once('-').map(|x| x.1).unwrap_or(fver);
        let short_head = short.split('-').next().unwrap_or(short);
        new_dirs = after
            .into_iter()
            .filter(|x| x.to_lowercase().contains("forge") && x.contains(short_head))
            .collect();
    }
    new_dirs.sort();
    new_dirs
        .into_iter()
        .next()
        .ok_or_else(|| i18n::tr_forge_fail(lang, code))
}

fn install_fabric(
    client: &Client,
    paths: &Paths,
    mc: &str,
    lver: &str,
    rep: &Reporter,
    lang: Lang,
) -> Result<String, String> {
    let vid = format!("fabric-loader-{}-{}", lver, mc);
    let p = paths.versions.join(&vid).join(format!("{}.json", vid));
    if !p.exists() {
        rep.status(i18n::strings(lang).fabric_dl);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let url = format!("{}/loader/{}/{}/profile/json", FABRIC_META, mc, lver);
        let data = http_get(client, &url, 3)?;
        fs::write(&p, data).map_err(|e| e.to_string())?;
    }
    Ok(vid)
}

fn install_optifine(
    client: &Client,
    paths: &Paths,
    mc: &str,
    entry: &OptiFineEntry,
    java: &Path,
    rep: &Reporter,
    lang: Lang,
) -> Result<String, String> {
    let typ = &entry.opt_type;
    let patch = &entry.patch;
    let tag = format!("{}_{}_{}", mc, typ, patch);
    let vid = format!("{}-OptiFine_{}_{}", mc, typ, patch);
    let p = paths.versions.join(&vid).join(format!("{}.json", vid));
    if p.exists() {
        return Ok(vid);
    }

    let jar = paths.cache.join(format!("OptiFine_{}.jar", tag));
    rep.status(i18n::strings(lang).of_dl);
    let url = format!("https://bmclapi2.bangbang93.com/optifine/{}/{}/{}", mc, typ, patch);
    download(client, &url, &jar, None, None, 3)?;

    let out = paths
        .libs
        .join("optifine")
        .join("OptiFine")
        .join(&tag)
        .join(format!("OptiFine-{}.jar", tag));
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    rep.status(i18n::strings(lang).of_patch);
    let vanilla = paths.versions.join(mc).join(format!("{}.jar", mc));
    let cmd = vec![
        java.to_string_lossy().to_string(),
        "-cp".to_string(),
        jar.to_string_lossy().to_string(),
        "optifine.Patcher".to_string(),
        vanilla.to_string_lossy().to_string(),
        jar.to_string_lossy().to_string(),
        out.to_string_lossy().to_string(),
    ];
    let code = run_proc(&cmd, &paths.root, rep)?;
    if code != 0 || !out.exists() {
        return Err(i18n::tr_of_fail(lang, code));
    }

    let mut libs = vec![json!({ "name": format!("optifine:OptiFine:{}", tag) })];
    let mut lw: Option<String> = None;
    let re = Regex::new(r"^launchwrapper-of-([\d.]+)\.jar$").unwrap();
    if let Ok(file) = File::open(&jar) {
        if let Ok(mut archive) = zip::ZipArchive::new(file) {
            for i in 0..archive.len() {
                if let Ok(mut zf) = archive.by_index(i) {
                    let name = zf.name().to_string();
                    if let Some(caps) = re.captures(&name) {
                        let ver = caps[1].to_string();
                        lw = Some(ver.clone());
                        let dst = paths
                            .libs
                            .join("optifine")
                            .join("launchwrapper-of")
                            .join(&ver)
                            .join(format!("launchwrapper-of-{}.jar", ver));
                        if let Some(parent) = dst.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        if let Ok(mut f) = File::create(&dst) {
                            let _ = std::io::copy(&mut zf, &mut f);
                        }
                    }
                }
            }
        }
    }

    if let Some(ver) = lw {
        libs.push(json!({ "name": format!("optifine:launchwrapper-of:{}", ver) }));
    } else {
        libs.push(json!({
            "name": "net.minecraft:launchwrapper:1.12",
            "url": "https://libraries.minecraft.net/"
        }));
    }

    let parent_raw =
        fs::read_to_string(paths.versions.join(mc).join(format!("{}.json", mc)))
            .map_err(|e| e.to_string())?;
    let parent: Value = serde_json::from_str(&parent_raw).map_err(|e| e.to_string())?;

    let mut prof = Map::new();
    prof.insert("id".to_string(), Value::String(vid.clone()));
    prof.insert("inheritsFrom".to_string(), Value::String(mc.to_string()));
    prof.insert("type".to_string(), Value::String("release".to_string()));
    if let Some(t) = parent.get("time") {
        prof.insert("time".to_string(), t.clone());
    }
    if let Some(rt) = parent.get("releaseTime") {
        prof.insert("releaseTime".to_string(), rt.clone());
    }
    prof.insert(
        "mainClass".to_string(),
        Value::String("net.minecraft.launchwrapper.Launch".to_string()),
    );
    prof.insert("libraries".to_string(), Value::Array(libs));
    if parent.get("arguments").is_some() {
        prof.insert(
            "arguments".to_string(),
            json!({
                "game": ["--tweakClass", "optifine.OptiFineTweaker"],
                "jvm": []
            }),
        );
    } else {
        let mc_args = parent
            .get("minecraftArguments")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        prof.insert(
            "minecraftArguments".to_string(),
            Value::String(format!("{} --tweakClass optifine.OptiFineTweaker", mc_args)),
        );
    }

    if let Some(parent_dir) = p.parent() {
        fs::create_dir_all(parent_dir).map_err(|e| e.to_string())?;
    }
    let out_json = serde_json::to_string_pretty(&Value::Object(prof)).map_err(|e| e.to_string())?;
    fs::write(&p, out_json).map_err(|e| e.to_string())?;
    Ok(vid)
}

fn link_shared(paths: &Paths, gamedir: &Path, rep: &Reporter, shared: bool, lang: Lang) {
    for &n in SHARED_DIRS {
        let target = paths.root.join(n);
        let link = gamedir.join(n);
        let res: Result<(), String> = (|| {
            let link_exists = fs::symlink_metadata(&link).is_ok();
            let is_same_link = link_exists
                && fs::canonicalize(&link).ok() == fs::canonicalize(&target).ok();

            if !shared {
                if is_same_link {
                    let _ = fs::remove_dir(&link).or_else(|_| fs::remove_file(&link));
                }
                fs::create_dir_all(&link).map_err(|e| e.to_string())?;
                return Ok(());
            }

            if is_same_link {
                return Ok(());
            }

            if let Ok(meta) = fs::symlink_metadata(&link) {
                if meta.file_type().is_symlink() {
                    let _ = fs::remove_file(&link).or_else(|_| fs::remove_dir(&link));
                } else if meta.is_dir() {
                    if let Ok(entries) = fs::read_dir(&link) {
                        for entry in entries.flatten() {
                            let dst = target.join(entry.file_name());
                            if !dst.exists() {
                                let _ = fs::rename(entry.path(), dst);
                            }
                        }
                    }
                    let _ = fs::remove_dir(&link);
                }
            }

            #[cfg(target_os = "windows")]
            {
                let mut c = Command::new("cmd");
                c.args(["/c", "mklink", "/J"])
                    .arg(&link)
                    .arg(&target)
                    .creation_flags(CREATE_NO_WINDOW);
                let out = c.output().map_err(|e| e.to_string())?;
                if !out.status.success() {
                    rep.log(i18n::tr_share_fail(lang, n));
                }
            }
            #[cfg(unix)]
            {
                if std::os::unix::fs::symlink(&target, &link).is_err() {
                    rep.log(i18n::tr_share_fail(lang, n));
                }
            }
            Ok(())
        })();

        if let Err(e) = res {
            rep.log(i18n::tr_share_err(lang, n, &e));
        }
    }
}

fn prepare_libraries(
    client: &Client,
    paths: &Paths,
    data: &Value,
    rep: &Reporter,
    lang: Lang,
) -> Result<(Vec<PathBuf>, Vec<(PathBuf, Vec<String>)>), String> {
    let mut cp = Vec::new();
    let mut seen = HashSet::new();
    let mut jobs = Vec::new();
    let mut natives = Vec::new();

    if let Some(libs) = data.get("libraries").and_then(|v| v.as_array()) {
        for lib in libs {
            if !rule_ok(lib.get("rules")) {
                continue;
            }
            let dl = lib.get("downloads");
            let nat = lib.get("natives");
            if let Some(nat_os) = nat
                .and_then(|v| v.get(OS_NAME))
                .and_then(|v| v.as_str())
            {
                let clf_key = nat_os.replace("${arch}", "64");
                if let Some(a) = dl
                    .and_then(|d| d.get("classifiers"))
                    .and_then(|c| c.get(&clf_key))
                {
                    if let (Some(url), Some(rel)) = (
                        a.get("url").and_then(|v| v.as_str()),
                        a.get("path").and_then(|v| v.as_str()),
                    ) {
                        let mut path = paths.libs.clone();
                        for part in rel.split('/') {
                            path.push(part);
                        }
                        jobs.push(DownloadJob {
                            url: url.to_string(),
                            path: path.clone(),
                            sha1: a.get("sha1").and_then(|v| v.as_str()).map(str::to_string),
                            size: a.get("size").and_then(|v| v.as_u64()),
                            optional: false,
                        });
                        let excl = lib
                            .get("extract")
                            .and_then(|e| e.get("exclude"))
                            .and_then(|e| e.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|v| v.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default();
                        natives.push((path, excl));
                    }
                }
            }

            let art = dl.and_then(|d| d.get("artifact"));
            if art.is_some() || nat.is_none() {
                let name = lib.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let key = lib_key(name);
                if seen.contains(&key) {
                    continue;
                }
                seen.insert(key);
                let path = if let Some(a) = art {
                    let rel = a.get("path").and_then(|v| v.as_str()).unwrap_or("");
                    let mut p = paths.libs.clone();
                    for part in rel.split('/') {
                        p.push(part);
                    }
                    let url = a
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    jobs.push(DownloadJob {
                        url,
                        path: p.clone(),
                        sha1: a.get("sha1").and_then(|v| v.as_str()).map(str::to_string),
                        size: a.get("size").and_then(|v| v.as_u64()),
                        optional: false,
                    });
                    p
                } else {
                    let rel = maven_path(name);
                    let mut p = paths.libs.clone();
                    for part in rel.split('/') {
                        p.push(part);
                    }
                    let base = lib
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("https://libraries.minecraft.net/");
                    let url = format!("{}/{}", base.trim_end_matches('/'), rel);
                    jobs.push(DownloadJob {
                        url,
                        path: p.clone(),
                        sha1: None,
                        size: None,
                        optional: true,
                    });
                    p
                };
                cp.push(path);
            }
        }
    }

    run_jobs(client, jobs, rep, i18n::strings(lang).dl_libs, lang)?;
    let cp_existing = cp.into_iter().filter(|p| p.exists()).collect();
    Ok((cp_existing, natives))
}

fn prepare_assets(
    client: &Client,
    paths: &Paths,
    data: &Value,
    gamedir: &Path,
    rep: &Reporter,
    lang: Lang,
) -> Result<(String, PathBuf), String> {
    let idx = data
        .get("assetIndex")
        .ok_or_else(|| "Missing assetIndex".to_string())?;
    let idx_id = idx
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing assetIndex.id".to_string())?
        .to_string();
    let idx_url = idx
        .get("url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing assetIndex.url".to_string())?;
    let idx_sha1 = idx.get("sha1").and_then(|v| v.as_str());

    let ipath = paths.assets.join("indexes").join(format!("{}.json", idx_id));
    download(client, idx_url, &ipath, idx_sha1, None, 3)?;

    let raw = fs::read_to_string(&ipath).map_err(|e| e.to_string())?;
    let index: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let objects = index
        .get("objects")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "Missing asset objects".to_string())?;

    let mut jobs = Vec::with_capacity(objects.len());
    for o in objects.values() {
        if let (Some(h), Some(size)) = (
            o.get("hash").and_then(|v| v.as_str()),
            o.get("size").and_then(|v| v.as_u64()),
        ) {
            if h.len() >= 2 {
                let prefix = &h[..2];
                jobs.push(DownloadJob {
                    url: format!("https://resources.download.minecraft.net/{}/{}", prefix, h),
                    path: paths.assets.join("objects").join(prefix).join(h),
                    sha1: None,
                    size: Some(size),
                    optional: false,
                });
            }
        }
    }
    run_jobs(client, jobs, rep, i18n::strings(lang).dl_assets, lang)?;

    let mut game_assets = paths.assets.clone();
    let is_virtual = index.get("virtual").and_then(|v| v.as_bool()) == Some(true);
    let is_map = index.get("map_to_resources").and_then(|v| v.as_bool()) == Some(true);
    if is_virtual || is_map {
        game_assets = if is_virtual {
            paths.assets.join("virtual").join("legacy")
        } else {
            gamedir.join("resources")
        };
        for (name, o) in objects {
            if let Some(h) = o.get("hash").and_then(|v| v.as_str()) {
                if h.len() >= 2 {
                    let mut dst = game_assets.clone();
                    for part in name.split('/') {
                        dst.push(part);
                    }
                    if !dst.exists() {
                        if let Some(parent) = dst.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let src = paths.assets.join("objects").join(&h[..2]).join(h);
                        let _ = fs::copy(src, dst);
                    }
                }
            }
        }
    }

    Ok((idx_id, game_assets))
}

fn extract_natives(natives: &[(PathBuf, Vec<String>)], ndir: &Path) -> Result<(), String> {
    fs::create_dir_all(ndir).map_err(|e| e.to_string())?;
    for (path, excl) in natives {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        for i in 0..archive.len() {
            let mut zf = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = zf.name().to_string();
            if name.ends_with('/') || excl.iter().any(|e| name.starts_with(e)) {
                continue;
            }
            let Some(rel) = zf.enclosed_name() else {
                continue;
            };
            let dst = ndir.join(rel);
            if !dst.exists() {
                if let Some(parent) = dst.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let mut out = File::create(&dst).map_err(|e| e.to_string())?;
                std::io::copy(&mut zf, &mut out).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

fn build_command(
    paths: &Paths,
    java: &Path,
    data: &Value,
    vid: &str,
    nick: &str,
    ram: u32,
    cp: &[PathBuf],
    ndir: &Path,
    gamedir: &Path,
    idx_id: &str,
    game_assets: &Path,
) -> Result<Vec<String>, String> {
    let root = data
        .get("_root")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing _root".to_string())?;
    let mut cp_all: Vec<PathBuf> = cp.to_vec();
    cp_all.push(paths.versions.join(root).join(format!("{}.jar", root)));
    let sep = if IS_WIN { ";" } else { ":" };
    let cp_str = cp_all
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(sep);

    let vtype = data
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("release");
    let main_class = data
        .get("mainClass")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing mainClass".to_string())?;

    let vars: Vec<(&str, String)> = vec![
        ("auth_player_name", nick.to_string()),
        ("version_name", vid.to_string()),
        ("game_directory", gamedir.to_string_lossy().to_string()),
        ("assets_root", paths.assets.to_string_lossy().to_string()),
        ("assets_index_name", idx_id.to_string()),
        ("auth_uuid", offline_uuid(nick)),
        ("auth_access_token", "0".to_string()),
        ("auth_session", "0".to_string()),
        ("clientid", "skl".to_string()),
        ("auth_xuid", "0".to_string()),
        ("user_type", "legacy".to_string()),
        ("version_type", vtype.to_string()),
        ("user_properties", "{}".to_string()),
        ("natives_directory", ndir.to_string_lossy().to_string()),
        ("launcher_name", "SKL".to_string()),
        ("launcher_version", APP_VER.to_string()),
        ("classpath", cp_str),
        ("library_directory", paths.libs.to_string_lossy().to_string()),
        ("classpath_separator", sep.to_string()),
        ("game_assets", game_assets.to_string_lossy().to_string()),
    ];

    let (jvm, game) = if let Some(args) = data.get("arguments") {
        (
            collect_args(args.get("jvm")),
            collect_args(args.get("game")),
        )
    } else {
        let jvm = vec![
            "-Djava.library.path=${natives_directory}".to_string(),
            "-cp".to_string(),
            "${classpath}".to_string(),
        ];
        let game = data
            .get("minecraftArguments")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .split_whitespace()
            .map(str::to_string)
            .collect();
        (jvm, game)
    };

    let sub = |mut s: String| -> String {
        for (k, val) in &vars {
            let pat = format!("${{{}}}", k);
            if s.contains(&pat) {
                s = s.replace(&pat, val);
            }
        }
        s
    };

    let mut cmd = vec![
        java.to_string_lossy().to_string(),
        format!("-Xmx{}M", ram),
        "-Xms512M".to_string(),
    ];
    cmd.extend(OFFLINE_API.iter().map(|s| s.to_string()));
    cmd.extend(jvm.into_iter().map(sub));
    cmd.push(main_class.to_string());
    cmd.extend(game.into_iter().map(sub));
    Ok(cmd)
}

pub struct LaunchParams {
    pub paths: Paths,
    pub nick: String,
    pub mc: String,
    pub loader: Loader,
    pub lver: String,
    pub ram: u32,
    pub inst: String,
    pub hide_on_launch: bool,
    pub shared_folders: bool,
    pub download_only: bool,
    pub lang: Lang,
    pub manifest_entry: VersionEntry,
    pub optifine_entry: Option<OptiFineEntry>,
}

pub fn launch_game(params: LaunchParams, rep: Reporter) {
    let lang = params.lang;
    let mut hidden = false;

    let res = (|| -> Result<(), String> {
        let client = make_client(60);
        let vdata = ensure_vanilla(&client, &params.paths, &params.manifest_entry, &rep, lang)?;
        let java_major = vdata
            .get("javaVersion")
            .and_then(|j| j.get("majorVersion"))
            .and_then(|m| m.as_u64())
            .unwrap_or(8) as u32;
        let java = ensure_java(&params.paths, java_major, &rep, lang)?;

        let vid = match params.loader {
            Loader::Vanilla => params.mc.clone(),
            Loader::Forge => {
                let fver = format!("{}-{}", params.mc, params.lver);
                match forge_installed(&params.paths.versions, &fver) {
                    Some(v) => v,
                    None => install_forge(&client, &params.paths, &fver, &java, &rep, lang)?,
                }
            }
            Loader::Fabric => {
                install_fabric(&client, &params.paths, &params.mc, &params.lver, &rep, lang)?
            }
            Loader::OptiFine => {
                let entry = params
                    .optifine_entry
                    .as_ref()
                    .ok_or_else(|| i18n::strings(lang).no_lver.to_string())?;
                install_optifine(&client, &params.paths, &params.mc, entry, &java, &rep, lang)?
            }
        };

        let data = load_version(&params.paths.versions, &vid)?;
        let gamedir = params.paths.instances.join(&params.inst);
        fs::create_dir_all(&gamedir).map_err(|e| e.to_string())?;
        link_shared(&params.paths, &gamedir, &rep, params.shared_folders, lang);

        let (cp, natives) = prepare_libraries(&client, &params.paths, &data, &rep, lang)?;
        let (idx_id, game_assets) =
            prepare_assets(&client, &params.paths, &data, &gamedir, &rep, lang)?;

        let root = data
            .get("_root")
            .and_then(|v| v.as_str())
            .unwrap_or(&params.mc);
        let ndir = params.paths.versions.join(root).join("natives");
        extract_natives(&natives, &ndir)?;

        let cmd = build_command(
            &params.paths,
            &java,
            &data,
            &vid,
            &params.nick,
            params.ram,
            &cp,
            &ndir,
            &gamedir,
            &idx_id,
            &game_assets,
        )?;

        if params.download_only {
            rep.status(i18n::strings(lang).installed_ok);
            return Ok(());
        }

        rep.status(i18n::strings(lang).game_start);
        rep.log(format!("{}{}", i18n::strings(lang).log_launch, vid));

        let mut command = Command::new(&cmd[0]);
        command
            .args(&cmd[1..])
            .current_dir(&gamedir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(target_os = "windows")]
        command.creation_flags(CREATE_NO_WINDOW);

        let mut child = command.spawn().map_err(|e| e.to_string())?;
        rep.status(i18n::strings(lang).game_run);
        if params.hide_on_launch {
            hidden = true;
            rep.send(UiEvent::HideWindow);
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let rep_err = rep.clone();
        let err_thread = stderr.map(|se| {
            std::thread::spawn(move || {
                let reader = BufReader::new(se);
                for line in reader.lines().map_while(Result::ok) {
                    rep_err.log(line);
                }
            })
        });

        if let Some(so) = stdout {
            let reader = BufReader::new(so);
            for line in reader.lines().map_while(Result::ok) {
                rep.log(line);
            }
        }
        if let Some(t) = err_thread {
            let _ = t.join();
        }

        let status = child.wait().map_err(|e| e.to_string())?;
        let code = status.code().unwrap_or(-1);
        let msg = if code == 0 {
            i18n::strings(lang).game_closed.to_string()
        } else {
            format!(
                "{}{}",
                i18n::strings(lang).game_closed,
                i18n::tr_closed_code(lang, code)
            )
        };
        rep.status(msg);
        Ok(())
    })();

    if let Err(e) = res {
        rep.status(i18n::tr_err(lang, &e));
        rep.log(i18n::tr_err_log(lang, &e));
    }
    if hidden {
        rep.send(UiEvent::ShowWindow);
    }
    rep.send(UiEvent::Finished);
}
