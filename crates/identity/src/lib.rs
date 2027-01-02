//! Who this PC is and whom it trusts: keys, the ID, pairing with a one-time password, and TLS without a CA.
//! hotkey-hub has the same code for its side, the tests have the same values.

mod client;
mod id;
mod key;
mod key_folder;
mod password;
mod tls;

pub use client::{ClientFiles, create_client};
pub use id::{Id, is_fingerprint};
pub use key::{PrivateKey, PublicKey};
pub use key_folder::KeyFolder;
pub use password::{Role, SharedSecret, Spake};
pub use tls::{HUB_PROTOCOL, client_key, server_config};
