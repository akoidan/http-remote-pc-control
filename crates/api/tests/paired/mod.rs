//! The router as a paired hotkey-hub sees it.

use std::pin::Pin;
use std::sync::Arc;

use api::{
    ConnectService, Decision, ExecuteService, NativeThread, PairingSettings, PairingUi, Peer, Question, Switches,
};
use axum::{Extension, Router};
use identity::{Id, KeyFolder, PrivateKey};

struct NoUi;

impl PairingUi for NoUi {
    fn show_password(&self, _: &str, _: &str) {}

    fn ask(&self, _: Question) -> Pin<Box<dyn Future<Output = Decision> + Send>> {
        Box::pin(async { Decision::Decline })
    }
}

pub fn router(native: NativeThread, execute: Arc<dyn ExecuteService>, switches: &Switches) -> Router {
    let key = PrivateKey::from_seed([1; 32]).public_key().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let allowed = Arc::new(KeyFolder::new(dir.path().join("allowed")));
    allowed.save("main-pc", &key).unwrap();
    // remembers it, the folder isn't needed anymore
    allowed.name_of(&key).unwrap();
    let settings = PairingSettings { enabled: false, one_time_password: false, auto_accept: false };
    let connect = ConnectService::new(settings, Id::random(), key.clone(), allowed, Arc::new(NoUi));
    let peer = Peer { key: Some(key.clone()), own_key: key, only_pairing: false, address: None };
    api::router(native, execute, || 0.5, connect, switches).layer(Extension(peer))
}
