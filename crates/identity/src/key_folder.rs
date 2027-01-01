use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};

use crate::PublicKey;
use crate::key::write_new;

/// People can add and delete files while the app runs.
const REREAD_AFTER: Duration = Duration::from_secs(1);

/// Trusted public keys, one file `<name>.pub` for each.
pub struct KeyFolder {
    dir: PathBuf,
    cache: Mutex<Option<(Instant, HashMap<PublicKey, String>)>>,
}

impl KeyFolder {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, cache: Mutex::default() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Name of the file, if the key is trusted.
    pub fn name_of(&self, key: &PublicKey) -> Result<Option<String>> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let keys = match &mut *cache {
            Some((read, keys)) if read.elapsed() < REREAD_AFTER => keys,
            cache => &mut cache.insert((Instant::now(), self.read()?)).1,
        };
        Ok(keys.get(key).cloned())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.read()?.is_empty())
    }

    pub fn get(&self, name: &str) -> Result<Option<PublicKey>> {
        let path = self.path(name)?;
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(PublicKey::from_pem(&text).with_context(|| path.display().to_string())?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("Unable to read {}", path.display())),
        }
    }

    /// Like `save`, but only writes if something has changed.
    pub fn update(&self, name: &str, key: &PublicKey) -> Result<()> {
        // a broken file is replaced
        if self.get(name).is_ok_and(|old| old.as_ref() == Some(key)) { Ok(()) } else { self.save(name, key) }
    }

    /// Replaces the old key of this name.
    pub fn save(&self, name: &str, key: &PublicKey) -> Result<()> {
        let path = self.path(name)?;
        // never leaves half of a file: first a new one, then it takes the place of the old one
        let new = self.dir.join(format!("{name}.new"));
        let _ = fs::remove_file(&new);
        write_new(&new, &key.to_pem(), false)?;
        fs::rename(&new, &path).with_context(|| format!("Unable to write {}", path.display()))?;
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }

    /// The name comes from another PC, it must not lead out of the folder.
    fn path(&self, name: &str) -> Result<PathBuf> {
        ensure!(is_name(name), "\"{name}\" can't be a name: only letters, digits, - and _ are allowed");
        Ok(self.dir.join(format!("{name}.pub")))
    }

    fn read(&self) -> Result<HashMap<PublicKey, String>> {
        let error = || format!("Unable to read {}", self.dir.display());
        let files = match fs::read_dir(&self.dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
            files => files.with_context(error)?,
        };
        let mut keys = HashMap::new();
        for file in files {
            let path = file.with_context(error)?.path();
            if path.extension().is_none_or(|extension| extension != "pub") {
                continue;
            }
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            // one broken file must not lock out everybody else
            if let Some(key) = fs::read_to_string(&path).ok().and_then(|text| PublicKey::from_pem(&text).ok()) {
                keys.insert(key, name);
            }
        }
        Ok(keys)
    }
}

fn is_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PrivateKey;

    fn key(seed: u8) -> PublicKey {
        PrivateKey::from_seed([seed; 32]).public_key().unwrap()
    }

    #[test]
    fn saved_keys_are_trusted_until_the_file_is_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let folder = KeyFolder::new(temp.path().join("allowed"));
        assert_eq!(folder.name_of(&key(1)).unwrap(), None);
        folder.save("main-pc", &key(1)).unwrap();
        folder.save("laptop", &key(2)).unwrap();
        fs::write(temp.path().join("allowed/broken.pub"), "?").unwrap();
        assert_eq!(folder.name_of(&key(1)).unwrap().as_deref(), Some("main-pc"));
        assert_eq!(folder.get("laptop").unwrap(), Some(key(2)));
        assert!(folder.get("broken").is_err());

        folder.save("main-pc", &key(3)).unwrap();
        assert_eq!(folder.name_of(&key(1)).unwrap(), None);
        assert_eq!(folder.name_of(&key(3)).unwrap().as_deref(), Some("main-pc"));

        fs::remove_file(temp.path().join("allowed/laptop.pub")).unwrap();
        folder.cache.lock().unwrap().as_mut().unwrap().0 -= REREAD_AFTER;
        assert_eq!(folder.name_of(&key(2)).unwrap(), None);
    }

    #[test]
    fn update_repairs_the_file() {
        let temp = tempfile::tempdir().unwrap();
        let folder = KeyFolder::new(temp.path().to_owned());
        for old in [None, Some("?".to_owned()), Some(key(2).to_pem()), Some(key(1).to_pem())] {
            if let Some(old) = old {
                fs::write(temp.path().join("main-pc.pub"), old).unwrap();
            }
            folder.update("main-pc", &key(1)).unwrap();
            assert_eq!(folder.get("main-pc").unwrap(), Some(key(1)));
        }
    }

    #[test]
    fn names_stay_in_the_folder() {
        let temp = tempfile::tempdir().unwrap();
        let folder = KeyFolder::new(temp.path().join("allowed"));
        for name in ["../main-pc", "a/b", "a\\b", "C:x", ".", "", "a.b", &"a".repeat(65)] {
            assert!(folder.save(name, &key(1)).is_err(), "{name}");
        }
        assert!(!temp.path().join("main-pc.pub").exists());
    }
}
