use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use identity::PublicKey;
use tracing::{error, warn};

use crate::connect::service::ConnectService;
use crate::error::ApiError;

/// Who sent a request. The server adds it to each one, it comes from the connection and can't be faked by the client.
#[derive(Clone, Debug)]
pub struct Peer {
    /// The client has proved that it owns this key. `None` for HTTPS clients without a certificate.
    pub key: Option<PublicKey>,
    /// The key that this PC showed to the client.
    pub own_key: PublicKey,
    /// Everybody can calculate the key of the ID, so nothing else may be done with it.
    pub only_pairing: bool,
    pub address: Option<IpAddr>,
}

/// For all endpoints except `/connect`. Without a `Peer` nobody gets in.
pub async fn only_known_keys(
    State(connect): State<ConnectService>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let peer = request.extensions().get::<Peer>();
    let key = peer.filter(|peer| !peer.only_pairing).and_then(|peer| peer.key.as_ref());
    let name = key.map(|key| connect.allowed().name_of(key)).transpose().map_err(|e| {
        error!("{e:#}");
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "Unable to read the allowed public keys")
    })?;
    if name.flatten().is_some() {
        return Ok(next.run(request).await);
    }
    REFUSED.log(peer);
    Err(ApiError::new(StatusCode::UNAUTHORIZED, "This client isn't paired with this PC"))
}

/// One line a minute, so that nobody can flood the log.
struct Refused(Mutex<(Option<Instant>, u32)>);

static REFUSED: Refused = Refused(Mutex::new((None, 0)));

impl Refused {
    fn log(&self, peer: Option<&Peer>) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.1 += 1;
        if state.0.is_some_and(|last| last.elapsed() < Duration::from_secs(60)) {
            return;
        }
        let who = peer
            .and_then(|peer| peer.key.as_ref())
            .map_or("without a key".to_owned(), |key| format!("[{}]", key.fingerprint()));
        let from = peer.and_then(|peer| peer.address).map(|address| format!(" from {address}")).unwrap_or_default();
        let times = if state.1 > 1 { format!(", {} requests since the last message", state.1) } else { String::new() };
        warn!("Refused unknown PC {who}{from}{times}");
        *state = (Some(Instant::now()), 0);
    }
}
