//! Where the credential lives.

use print_core::Vault;

/// The Windows Credential Manager: only this person, on this computer.
#[cfg(windows)]
pub fn open(_: &std::path::Path) -> Box<dyn Vault> {
    struct Windows;

    impl Windows {
        fn entry() -> Result<keyring::Entry, String> {
            keyring::Entry::new("com.kopiandhearth.print", "server").map_err(|e| e.to_string())
        }
    }

    impl Vault for Windows {
        fn read(&self) -> Option<String> {
            Self::entry().ok()?.get_password().ok()
        }

        fn write(&self, credential: Option<&str>) -> Result<(), String> {
            let entry = Self::entry()?;
            match credential {
                Some(credential) => entry.set_password(credential).map_err(|e| e.to_string()),
                None => match entry.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                    Err(error) => Err(error.to_string()),
                },
            }
        }
    }

    Box::new(Windows)
}

/// For developers on Linux and macOS: a file that only they can read. The
/// program is delivered for Windows only.
#[cfg(not(windows))]
pub fn open(folder: &std::path::Path) -> Box<dyn Vault> {
    use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};

    struct File(PathBuf);

    impl Vault for File {
        fn read(&self) -> Option<String> {
            fs::read_to_string(&self.0).ok().filter(|text| !text.is_empty())
        }

        fn write(&self, credential: Option<&str>) -> Result<(), String> {
            let Some(credential) = credential else {
                return match fs::remove_file(&self.0) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        Err(error.to_string())
                    }
                    _ => Ok(()),
                };
            };
            let mut file = fs::OpenOptions::new();
            let file = file.create(true).write(true).truncate(true).mode(0o600).open(&self.0);
            file.and_then(|mut f| f.write_all(credential.as_bytes())).map_err(|e| e.to_string())
        }
    }

    Box::new(File(folder.join("credential")))
}
