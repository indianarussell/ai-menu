//! What the program remembers between starts.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How the computer reaches a printer. USB comes with step P2.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Connection {
    /// Ethernet or Wi-Fi, normally port 9100.
    Network { host: String, port: u16 },
    /// Shows its slips on the screen. For practice.
    Screen,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterSettings {
    pub id: Uuid,
    pub name: String,
    pub paper_dots: u32,
    pub connection: Connection,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The restaurant's web address, such as `https://kopi.example.com`.
    pub server: String,
    pub outlet: String,
    pub printers: Vec<PrinterSettings>,
}

impl Settings {
    fn file(folder: &Path) -> PathBuf {
        folder.join("settings.json")
    }

    /// Starts afresh if the file is missing or damaged.
    pub fn load(folder: &Path) -> Self {
        let text = fs::read_to_string(Self::file(folder)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        write_whole(&Self::file(folder), &serde_json::to_vec_pretty(self)?)
    }
}

/// Writes beside the file first, so a power cut leaves the old one or the new
/// one and never half of it.
pub(crate) fn write_whole(file: &Path, data: &[u8]) -> io::Result<()> {
    use io::Write;
    let beside = file.with_extension("new");
    let mut new = fs::File::create(&beside)?;
    new.write_all(data)?;
    new.sync_all()?;
    drop(new);
    fs::rename(beside, file)
}

/// Where the credential lives: the operating system's own safe, never a file
/// of ours.
pub trait Vault: Send + Sync {
    fn read(&self) -> Option<String>;
    fn write(&self, credential: Option<&str>) -> Result<(), String>;
}

/// For tests.
#[derive(Default)]
pub struct MemoryVault(Mutex<Option<String>>);

impl Vault for MemoryVault {
    fn read(&self) -> Option<String> {
        self.0.lock().ok()?.clone()
    }

    fn write(&self, credential: Option<&str>) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = credential.map(str::to_owned);
        Ok(())
    }
}
