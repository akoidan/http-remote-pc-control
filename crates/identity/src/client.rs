use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};
use rcgen::{KeyPair, PublicKeyData};

use crate::key::write_new;
use crate::tls::certificate;
use crate::{KeyFolder, PublicKey};

/// What a program other than hotkey-hub needs to call the API.
pub struct ClientFiles {
    pub certificate: PathBuf,
    pub key: PathBuf,
}

/// Makes a key with a certificate in `dir` and allows it. Never replaces files. ECDSA, because Windows, browsers and
/// Postman don't know Ed25519.
pub fn create_client(name: &str, dir: &Path, allowed: &KeyFolder) -> Result<ClientFiles> {
    // also checks the name, before it becomes a path
    ensure!(allowed.get(name)?.is_none(), "{name} already exists in {}", allowed.dir().display());
    let files = ClientFiles { certificate: dir.join(format!("{name}.crt")), key: dir.join(format!("{name}.key")) };
    for path in [&files.certificate, &files.key] {
        ensure!(!path.exists(), "{} already exists", path.display());
    }
    let key = KeyPair::generate()?;
    write_new(&files.key, &key.serialize_pem(), true)?;
    write_new(&files.certificate, &certificate(&key, name, &[])?, false)?;
    allowed.save(name, &PublicKey(key.subject_public_key_info()))?;
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_replaces_anything() {
        let temp = tempfile::tempdir().unwrap();
        let allowed = KeyFolder::new(temp.path().join("allowed"));
        let create = |name| create_client(name, temp.path(), &allowed).map(|_| ()).map_err(|e| e.to_string());
        create("postman").unwrap();
        let key = allowed.get("postman").unwrap();
        assert!(key.is_some());
        assert!(create("postman").unwrap_err().contains("postman already exists in"));
        assert_eq!(allowed.get("postman").unwrap(), key);
        // not allowed anymore, but the files are still there
        std::fs::remove_file(temp.path().join("allowed/postman.pub")).unwrap();
        assert!(create("postman").unwrap_err().contains("postman.crt already exists"));
        assert!(create("../postman").unwrap_err().contains("can't be a name"));
    }
}
