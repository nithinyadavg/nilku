//! What Nilku remembers between runs: spaces, their look, shortcuts, pinned tabs
//! and settings. Never browsing history.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io, path::{Path, PathBuf}};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub engine: String,
    pub sleep_minutes: u64,
    pub auto_stack: bool,
    pub shorts_in_mini: bool,
    /// Site → stack name, chosen by the person. Empty name: never stack.
    pub stacks: BTreeMap<String, String>,
    /// Profiles that stay signed in, with the name of their cookie store.
    pub kept: BTreeMap<String, String>,
    /// Appearance shared by all spaces. Drawn by ui/look.js.
    pub chrome: Value,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: if cfg!(target_os = "linux") { "DuckDuckGo" } else { "Google" }.into(),
            sleep_minutes: 15,
            auto_stack: true,
            shorts_in_mini: true,
            stacks: BTreeMap::new(),
            kept: BTreeMap::new(),
            chrome: Value::Null,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Shortcut {
    pub name: String,
    pub url: String,
}

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub settings: Settings,
    pub spaces: Vec<SavedSpace>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SavedSpace {
    pub key: String,
    pub name: String,
    pub profile: String,
    pub look: Value,
    pub shortcuts: Option<Vec<Shortcut>>,
    pub pins: Vec<(String, String)>,
    /// Written by version 0.1, which only had named colours.
    #[serde(skip_serializing)]
    pub color: Option<String>,
}

/// The first page of a new space. People change these on the page itself.
pub fn starter_shortcuts(work: bool) -> Vec<Shortcut> {
    let mut list = vec![
        ("Gmail", "https://mail.google.com/mail/u/0/"),
        ("Gmail 2", "https://mail.google.com/mail/u/1/"),
        ("Outlook", "https://outlook.live.com/mail/"),
        ("Calendar", "https://calendar.google.com/"),
    ];
    list.extend(if work {
        [("Drive", "https://drive.google.com/"), ("GitHub", "https://github.com/"), ("LinkedIn", "https://www.linkedin.com/"), ("Notes", "nilku:notes")]
    } else {
        [("YouTube", "https://www.youtube.com/"), ("Netflix", "https://www.netflix.com/"), ("Prime Video", "https://www.primevideo.com/"), ("Notes", "nilku:notes")]
    });
    list.into_iter().map(|(n, u)| Shortcut { name: n.into(), url: u.into() }).collect()
}

/// 32 random hex digits, used to name spaces and cookie stores.
pub fn new_key() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system has no randomness");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn is_key(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn folder() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("Nilku"))
}
pub fn settings_file() -> Option<PathBuf> {
    Some(folder()?.join("nilku.json"))
}
#[cfg(not(target_os = "macos"))]
pub fn profiles() -> Option<PathBuf> {
    Some(folder()?.join("profiles"))
}

/// Marks the saved data as ours until we exit. `None` if another copy has it.
pub fn claim() -> Option<fs::File> {
    let dir = folder()?;
    fs::create_dir_all(&dir).ok()?;
    let f = fs::File::create(dir.join("in-use")).ok()?;
    f.try_lock().ok()?;
    Some(f)
}

/// Replaces a file in one step, readable only by its owner.
pub fn write(file: &Path, data: &[u8]) -> io::Result<()> {
    use io::Write;
    fs::create_dir_all(file.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let tmp = file.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    fs::rename(tmp, file)
}
