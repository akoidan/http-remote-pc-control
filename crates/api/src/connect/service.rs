use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::http::StatusCode;
use identity::{Id, KeyFolder, PublicKey, Role, SharedSecret, Spake};
use tokio::sync::Notify;
use tokio::time::Instant;
use tracing::{error, info, warn};

use crate::connect::dto::{AcceptRequest, AcceptResponse, ConnectRequest, ConnectResponse, PasswordMessage};
use crate::error::ApiError;
use crate::peer::Peer;

/// For one attempt, and for all since the start.
const TRIES: u32 = 3;
const ALL_TRIES: u32 = 10;
/// How long the one-time password works.
const ATTEMPT: Duration = Duration::from_secs(120);
const ANSWER: Duration = Duration::from_secs(60);
/// Every attempt is logged, and nobody should be able to flood the log.
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Decision {
    Accept,
    Decline,
    DeclineAndTurnOff,
}

pub struct Question {
    /// `main-pc [9FTA-M4XC-7KQD]`
    pub who: String,
    /// A PC with this name is already paired, and its key would be replaced.
    pub replaces: bool,
    /// Fingerprint of this PC, the user compares it with the one in hotkey-hub.
    pub own_fingerprint: String,
}

/// How the user of this PC is asked.
pub trait PairingUi: Send + Sync {
    fn show_password(&self, who: &str, password: &str);
    /// Dropping the future closes the question.
    fn ask(&self, question: Question) -> Pin<Box<dyn Future<Output = Decision> + Send>>;
}

#[derive(Clone, Copy, Debug)]
pub struct PairingSettings {
    pub enabled: bool,
    pub one_time_password: bool,
    pub auto_accept: bool,
}

struct Attempt {
    key: PublicKey,
    name: String,
    password: Option<String>,
    secret: Option<SharedSecret>,
    wrong: u32,
    until: Instant,
    /// The user is asked at the moment.
    asking: bool,
}

struct State {
    enabled: bool,
    wrong: u32,
    attempt: Option<Attempt>,
    last_start: Option<Instant>,
}

#[derive(Clone)]
pub struct ConnectService(Arc<Inner>);

struct Inner {
    settings: PairingSettings,
    id: Id,
    key: PublicKey,
    allowed: Arc<KeyFolder>,
    ui: Arc<dyn PairingUi>,
    state: Mutex<State>,
    turned_off: Notify,
}

impl ConnectService {
    /// `key` is the permanent one of this PC.
    pub fn new(
        settings: PairingSettings,
        id: Id,
        key: PublicKey,
        allowed: Arc<KeyFolder>,
        ui: Arc<dyn PairingUi>,
    ) -> Self {
        let state = Mutex::new(State { enabled: settings.enabled, wrong: 0, attempt: None, last_start: None });
        Self(Arc::new(Inner { settings, id, key, allowed, ui, state, turned_off: Notify::new() }))
    }

    pub(crate) fn allowed(&self) -> &KeyFolder {
        &self.0.allowed
    }

    /// Returns when nobody can pair anymore.
    pub async fn wait_until_off(&self) {
        let turned_off = self.0.turned_off.notified();
        if self.lock().enabled {
            turned_off.await;
        }
    }

    pub(crate) fn connect(&self, peer: &Peer, body: ConnectRequest) -> Result<ConnectResponse, ApiError> {
        let key = client_key(peer)?;
        let mut state = self.state()?;
        if state.attempt.as_ref().is_some_and(|a| a.asking || (a.key != *key && a.until > Instant::now())) {
            return Err(ApiError::new(StatusCode::CONFLICT, "Another PC is pairing with this one, try again later"));
        }
        if state.last_start.is_some_and(|last| last.elapsed() < PAUSE) {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many attempts to pair, try again in a second",
            ));
        }
        state.last_start = Some(Instant::now());
        let who = who(&body.name, key);
        let password = self.0.settings.one_time_password.then(|| format!("{:06}", rand::random_range(0..1_000_000)));
        info!("{who} wants to pair. The fingerprint of this PC is {}", self.0.key.fingerprint());
        state.attempt = Some(Attempt {
            key: key.clone(),
            name: body.name,
            password: password.clone(),
            secret: None,
            wrong: 0,
            until: Instant::now() + ATTEMPT,
            asking: false,
        });
        drop(state);
        if let Some(password) = &password {
            self.0.ui.show_password(&who, password);
        }
        Ok(ConnectResponse { one_time_password: password.is_some() })
    }

    pub(crate) fn password(&self, peer: &Peer, body: PasswordMessage) -> Result<PasswordMessage, ApiError> {
        let key = client_key(peer)?;
        let mut state = self.state()?;
        let attempt = state.attempt_of(key)?;
        let Some(password) = &attempt.password else {
            return Err(ApiError::new(StatusCode::BAD_REQUEST, "This PC doesn't use one-time passwords"));
        };
        let (spake, answer) = Spake::start(Role::Remote, password, key, &peer.own_key);
        let secret = spake.finish(&from_hex(&body.message)?).map_err(|e| bad_request(e.to_string()))?;
        attempt.secret = Some(secret);
        Ok(PasswordMessage { message: to_hex(&answer) })
    }

    pub(crate) async fn accept(&self, peer: &Peer, body: AcceptRequest) -> Result<AcceptResponse, ApiError> {
        let key = client_key(peer)?;
        let (name, proof) = self.check_password(key, body.proof)?;
        let who = who(&name, key);
        let failed = |e: anyhow::Error| {
            error!("{e:#}");
            ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "Unable to save the public key")
        };
        // from here on nobody else can start an attempt, so it has to end in every case
        let _end = EndAttempt(self);
        let decision = if self.0.settings.auto_accept && self.0.settings.one_time_password {
            Decision::Accept
        } else {
            let old = self.0.allowed.get(&name).unwrap_or_default();
            let question = Question {
                who: who.clone(),
                replaces: old.is_some_and(|old| old != *key),
                own_fingerprint: self.0.key.fingerprint(),
            };
            // not in the UI: a paused console can block it, and then a late answer must not count
            tokio::time::timeout(ANSWER, self.0.ui.ask(question)).await.unwrap_or_else(|_| {
                info!("Nobody answered for a minute");
                Decision::Decline
            })
        };
        if decision != Decision::Accept {
            info!("{who} was declined");
            if decision == Decision::DeclineAndTurnOff {
                self.lock().enabled = false;
                self.0.turned_off.notify_waiters();
                warn!("Pairing is turned off until the next start");
            }
            return Err(ApiError::new(StatusCode::FORBIDDEN, "The user of this PC declined"));
        }
        self.0.allowed.save(&name, key).map_err(failed)?;
        // hotkey-hub asks its user about it now, and the line from the start can be far away
        info!("{who} is paired and can control this PC. The fingerprint of this PC is {}", self.0.key.fingerprint());
        Ok(AcceptResponse { id: self.0.id.to_string(), public_key: self.0.key.to_pem(), proof })
    }

    /// Returns the name of the client and the proof for it.
    fn check_password(&self, key: &PublicKey, proof: Option<String>) -> Result<(String, Option<String>), ApiError> {
        let mut state = self.state()?;
        let attempt = state.attempt_of(key)?;
        let mut own_proof = None;
        if attempt.password.is_some() {
            let (Some(secret), Some(proof)) = (attempt.secret.take(), proof) else {
                return Err(ApiError::new(StatusCode::UNAUTHORIZED, "The one-time password is needed"));
            };
            if !secret.is_right(Role::Hub, key, &from_hex(&proof)?) {
                attempt.wrong += 1;
                let over = attempt.wrong >= TRIES;
                if over {
                    state.attempt = None;
                }
                let error = state.wrong_password(over);
                if !state.enabled {
                    self.0.turned_off.notify_waiters();
                }
                return Err(error);
            }
            own_proof = Some(to_hex(&secret.proof(Role::Remote, &self.0.key)));
        }
        attempt.asking = true;
        Ok((attempt.name.clone(), own_proof))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn state(&self) -> Result<MutexGuard<'_, State>, ApiError> {
        let state = self.lock();
        if !state.enabled {
            return Err(ApiError::new(StatusCode::FORBIDDEN, "Pairing is turned off on this PC"));
        }
        Ok(state)
    }
}

impl State {
    fn attempt_of(&mut self, key: &PublicKey) -> Result<&mut Attempt, ApiError> {
        let current = self.attempt.as_mut().filter(|a| a.key == *key && a.until > Instant::now() && !a.asking);
        current.ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "Call /connect first, or again if it expired"))
    }

    fn wrong_password(&mut self, over: bool) -> ApiError {
        self.wrong += 1;
        warn!("Wrong one-time password, {} of {ALL_TRIES} tries", self.wrong);
        if self.wrong >= ALL_TRIES {
            self.enabled = false;
            self.attempt = None;
            warn!("Pairing is turned off after {ALL_TRIES} wrong tries. Restart the app to turn it on");
        }
        let hint = if over { ". Start again, there is a new one now" } else { "" };
        ApiError::new(StatusCode::UNAUTHORIZED, format!("Wrong one-time password{hint}"))
    }
}

struct EndAttempt<'a>(&'a ConnectService);

impl Drop for EndAttempt<'_> {
    fn drop(&mut self) {
        self.0.lock().attempt = None;
    }
}

fn who(name: &str, key: &PublicKey) -> String {
    format!("{name} [{}]", key.fingerprint())
}

fn client_key(peer: &Peer) -> Result<&PublicKey, ApiError> {
    peer.key.as_ref().ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "A client certificate is needed"))
}

fn bad_request(message: String) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, message)
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex(text: &str) -> Result<Vec<u8>, ApiError> {
    let digits: Option<Vec<u8>> = text.chars().map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok())).collect();
    let digits = digits.filter(|digits| digits.len() % 2 == 0).ok_or_else(|| bad_request("Wrong hex".to_owned()))?;
    Ok(digits.chunks(2).map(|pair| pair[0] << 4 | pair[1]).collect())
}
