use std::fmt;
use std::str::FromStr;

use anyhow::{Result, anyhow, ensure};

use crate::PrivateKey;

/// Without 0, O, 1 and I, they look alike.
const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
/// Changing it changes the key of every ID.
const SALT: &[u8] = b"http-remote-pc-control id v1";

/// `K7QM-2XRD`: 40 bits. Short enough to type, only used to find a PC.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Id(String);

impl Id {
    pub fn random() -> Self {
        Self::from_bytes(rand::random())
    }

    pub(crate) fn from_bytes(bytes: [u8; 5]) -> Self {
        Self(groups::<2>(&bytes))
    }

    /// Everybody who knows the ID can calculate it, so it must never be used for anything but pairing.
    pub fn key(&self) -> Result<PrivateKey> {
        let mut seed = [0; 32];
        argon2::Argon2::default()
            .hash_password_into(self.0.as_bytes(), SALT, &mut seed)
            .map_err(|e| anyhow!("Unable to calculate the key of {self}: {e}"))?;
        Ok(PrivateKey::from_seed(seed))
    }
}

/// Every group is 4 letters, 20 bits. Takes the first bits of `bytes`, at most 8 bytes.
pub(crate) fn groups<const COUNT: usize>(bytes: &[u8]) -> String {
    let mut first = [0; 8];
    first[..bytes.len()].copy_from_slice(bytes);
    let bits = u64::from_be_bytes(first);
    let letter = |i: usize| char::from(LETTERS[(bits >> (59 - 5 * i) & 31) as usize]);
    let group = |i: usize| (4 * i..4 * i + 4).map(letter).collect::<String>();
    std::array::from_fn::<_, COUNT, _>(group).join("-")
}

/// `9FTA-M4XC-7KQD`. People can mix it up with an ID.
pub fn is_fingerprint(text: &str) -> bool {
    let groups: Vec<_> = text.split('-').collect();
    groups.len() == 3 && groups.iter().all(|group| group.len() == 4 && group.bytes().all(|c| LETTERS.contains(&c)))
}

impl FromStr for Id {
    type Err = anyhow::Error;

    /// Also `k7qm2xrd`.
    fn from_str(text: &str) -> Result<Self> {
        let letters: String = text.chars().filter(|c| *c != '-').map(|c| c.to_ascii_uppercase()).collect();
        let valid = letters.len() == 8 && letters.bytes().all(|c| LETTERS.contains(&c));
        ensure!(valid, "\"{text}\" isn't an ID, it should look like K7QM-2XRD");
        Ok(Self(format!("{}-{}", &letters[..4], &letters[4..])))
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_be_typed_in_different_ways() {
        for text in ["K7QM-2XRD", "k7qm2xrd", "K7QM2XRD"] {
            assert_eq!(text.parse::<Id>().unwrap().to_string(), "K7QM-2XRD");
        }
        for text in ["K7QM-2XR", "K7QM-2XRDA", "K7QM-2XR0", "192.168.1.2", "", "éééé"] {
            assert!(text.parse::<Id>().is_err(), "{text}");
        }
        let random = Id::random();
        assert_eq!(random.to_string().parse::<Id>().unwrap(), random);
        assert_eq!(Id::from_bytes([0xff; 5]).to_string(), "ZZZZ-ZZZZ");
    }

    #[test]
    fn a_fingerprint_is_not_an_id() {
        let fingerprint = Id::random().key().unwrap().public_key().unwrap().fingerprint();
        assert!(is_fingerprint(&fingerprint) && fingerprint.parse::<Id>().is_err(), "{fingerprint}");
        for text in ["K7QM-2XRD", "9FTA-M4XC-7KQ", "9FTA-M4XC-7KQ0", "9fta-m4xc-7kqd", "192.168.1.2", ""] {
            assert!(!is_fingerprint(text), "{text}");
        }
    }

    /// hotkey-hub has to calculate the same.
    #[test]
    fn the_key_is_always_the_same() {
        let key = "K7QM-2XRD".parse::<Id>().unwrap().key().unwrap().public_key().unwrap();
        assert_eq!(key.fingerprint(), include_str!("../tests/fingerprint-of-K7QM-2XRD.txt").trim());
    }
}
