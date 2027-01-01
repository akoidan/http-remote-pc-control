use std::fmt;
use std::fs;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use rcgen::{KeyPair, PublicKeyData};
use sha2::{Digest, Sha256};

use crate::id::groups;

const PRIVATE: &str = "PRIVATE KEY";
const PUBLIC: &str = "PUBLIC KEY";
/// Before the 32 bytes of an Ed25519 key in PKCS #8, the format of `openssl genpkey -algorithm ed25519`.
const PRIVATE_START: [u8; 16] = [0x30, 0x2e, 2, 1, 0, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20];
/// Before the 32 bytes of a public Ed25519 key.
const PUBLIC_START: [u8; 12] = [0x30, 0x2a, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 3, 0x21, 0];

/// Ed25519. Has no `Debug`, so that it can't get into the logs.
#[derive(Clone)]
pub struct PrivateKey([u8; 32]);

impl PrivateKey {
    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self(seed)
    }

    /// Makes a new one if the file is missing. Never replaces a file: all pairings would be lost.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if !path.try_exists().with_context(|| format!("Unable to access {}", path.display()))? {
            let key = Self(rand::random());
            write_new(path, &pem(PRIVATE, key.pkcs8()), true)?;
            return Ok(key);
        }
        let wrong = || format!("{} isn't an Ed25519 private key. Delete it to get a new one", path.display());
        let text = fs::read_to_string(path).with_context(|| format!("Unable to read {}", path.display()))?;
        let file = pem::parse(text).with_context(wrong)?;
        let seed = file.contents().strip_prefix(&PRIVATE_START).filter(|_| file.tag() == PRIVATE);
        Ok(Self(seed.and_then(|seed| seed.try_into().ok()).with_context(wrong)?))
    }

    pub fn seed(&self) -> &[u8; 32] {
        &self.0
    }

    pub(crate) fn pkcs8(&self) -> Vec<u8> {
        [&PRIVATE_START[..], &self.0].concat()
    }

    pub(crate) fn key_pair(&self) -> Result<KeyPair> {
        Ok(KeyPair::from_pem(&pem(PRIVATE, self.pkcs8()))?)
    }

    pub fn public_key(&self) -> Result<PublicKey> {
        Ok(PublicKey(self.key_pair()?.subject_public_key_info()))
    }
}

/// Of any type, as it is in certificates (SubjectPublicKeyInfo). Ours are Ed25519, other programs can have RSA or ECDSA.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PublicKey(pub(crate) Vec<u8>);

impl PublicKey {
    pub fn from_ed25519(key: &[u8; 32]) -> Self {
        Self([&PUBLIC_START[..], key].concat())
    }

    pub fn ed25519(&self) -> Option<[u8; 32]> {
        self.0.strip_prefix(&PUBLIC_START)?.try_into().ok()
    }

    pub fn from_pem(text: &str) -> Result<Self> {
        let file = pem::parse(text).context("Not a public key in the PEM format")?;
        ensure!(file.tag() == PUBLIC, "Expected a PUBLIC KEY, but it's a {}", file.tag());
        Ok(Self(file.into_contents()))
    }

    pub fn to_pem(&self) -> String {
        pem(PUBLIC, self.0.clone())
    }

    /// `9FTA-M4XC-7KQD`: 60 bits, for people to compare. Longer than an ID, so that nobody types it instead of one.
    pub fn fingerprint(&self) -> String {
        let hash = Sha256::digest(&self.0);
        groups::<3>(&hash[..8])
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.fingerprint())
    }
}

pub(crate) fn pem(tag: &str, contents: Vec<u8>) -> String {
    pem::encode_config(&pem::Pem::new(tag, contents), pem::EncodeConfig::new().set_line_ending(pem::LineEnding::LF))
}

/// Fails if the file exists. On Linux only the user can read private ones.
pub(crate) fn write_new(path: &Path, text: &str, private: bool) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("Unable to create {}", dir.display()))?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, if private { 0o600 } else { 0o644 });
    #[cfg(not(unix))]
    let _ = private;
    options
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .with_context(|| format!("Unable to write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_key_is_made_once() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("new folder/private.key");
        let key = PrivateKey::load_or_create(&path).unwrap();
        assert!(fs::read_to_string(&path).unwrap().starts_with("-----BEGIN PRIVATE KEY-----\n"));
        assert_eq!(PrivateKey::load_or_create(&path).unwrap().seed(), key.seed());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::write(&path, "broken").unwrap();
        assert!(PrivateKey::load_or_create(&path).err().unwrap().to_string().contains("isn't an Ed25519 private key"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "broken");
    }

    #[test]
    fn public_keys_are_saved_as_pem() {
        let key = PrivateKey::from_seed([7; 32]).public_key().unwrap();
        assert_eq!(PublicKey::from_pem(&key.to_pem()).unwrap(), key);
        assert_eq!(PublicKey::from_ed25519(&key.ed25519().unwrap()), key);
        // the same as `openssl pkey -pubout` writes, and hotkey-hub has the same fingerprint
        assert_eq!(key.to_pem(), include_str!("../tests/seed-7.pub").replace('\r', ""));
        assert_eq!(key.fingerprint(), include_str!("../tests/fingerprint-of-seed-7.txt").trim());
        assert!(PublicKey::from_pem(&pem(PRIVATE, vec![1])).is_err());
    }
}
