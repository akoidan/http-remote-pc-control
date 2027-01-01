use anyhow::{Result, anyhow};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::PublicKey;

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    /// hotkey-hub
    Hub,
    /// http-remote-pc-control
    Remote,
}

/// Both PCs get the same secret if they know the same password (SPAKE2). Nobody can find out the password from the
/// messages, only try one for each exchange.
pub struct Spake(Spake2<Ed25519Group>);

impl Spake {
    /// `hub` and `remote` are the keys of this connection, so it fails if somebody is in between.
    pub fn start(role: Role, password: &str, hub: &PublicKey, remote: &PublicKey) -> (Self, Vec<u8>) {
        let (password, hub, remote) =
            (Password::new(password), Identity::new(hub.bytes()), Identity::new(remote.bytes()));
        let (spake, message) = match role {
            Role::Hub => Spake2::start_a(&password, &hub, &remote),
            Role::Remote => Spake2::start_b(&password, &hub, &remote),
        };
        (Self(spake), message)
    }

    pub fn finish(self, message: &[u8]) -> Result<SharedSecret> {
        self.0.finish(message).map(SharedSecret).map_err(|e| anyhow!("Wrong message: {e:?}"))
    }
}

pub struct SharedSecret(Vec<u8>);

impl SharedSecret {
    /// Shows that this side knows the password. `permanent` is the key that the other side should save.
    pub fn proof(&self, role: Role, permanent: &PublicKey) -> Vec<u8> {
        self.mac(role, permanent).finalize().into_bytes().to_vec()
    }

    /// Checks the proof of `role`.
    pub fn is_right(&self, role: Role, permanent: &PublicKey, proof: &[u8]) -> bool {
        self.mac(role, permanent).verify_slice(proof).is_ok()
    }

    fn mac(&self, role: Role, permanent: &PublicKey) -> Hmac<Sha256> {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.0).expect("any length is fine");
        mac.update(match role {
            Role::Hub => b"hub",
            Role::Remote => b"remote",
        });
        mac.update(permanent.bytes());
        mac
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PrivateKey;

    fn key(seed: u8) -> PublicKey {
        PrivateKey::from_seed([seed; 32]).public_key().unwrap()
    }

    fn exchange(hub: (&str, u8, u8), remote: (&str, u8, u8)) -> (SharedSecret, SharedSecret) {
        let (a, from_a) = Spake::start(Role::Hub, hub.0, &key(hub.1), &key(hub.2));
        let (b, from_b) = Spake::start(Role::Remote, remote.0, &key(remote.1), &key(remote.2));
        (a.finish(&from_b).unwrap(), b.finish(&from_a).unwrap())
    }

    #[test]
    fn only_the_same_password_and_keys_fit() {
        let (hub, remote) = exchange(("482913", 1, 2), ("482913", 1, 2));
        assert!(remote.is_right(Role::Hub, &key(1), &hub.proof(Role::Hub, &key(1))));
        assert!(hub.is_right(Role::Remote, &key(3), &remote.proof(Role::Remote, &key(3))));
        // another permanent key, or its own proof sent back
        assert!(!hub.is_right(Role::Remote, &key(4), &remote.proof(Role::Remote, &key(3))));
        assert!(!hub.is_right(Role::Remote, &key(1), &hub.proof(Role::Hub, &key(1))));

        // wrong password, and somebody in between with an own key for each side
        for other in [("482914", 1, 2), ("482913", 9, 2), ("482913", 1, 9)] {
            let (hub, remote) = exchange(("482913", 1, 2), other);
            assert!(!remote.is_right(Role::Hub, &key(1), &hub.proof(Role::Hub, &key(1))));
        }
    }
}
