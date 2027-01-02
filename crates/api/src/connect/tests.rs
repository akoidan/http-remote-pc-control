use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request};
use identity::{Id, KeyFolder, PrivateKey, PublicKey, Role, Spake};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{
    ConnectService, Decision, NativeThread, OsExecuteService, PairingSettings, PairingUi, Peer, Question, Switches,
};

fn key(seed: u8) -> PublicKey {
    PrivateKey::from_seed([seed; 32]).public_key().unwrap()
}

/// hotkey-hub, the key of this connection, and the permanent key of this PC.
const HUB: u8 = 1;
const CONNECTION: u8 = 2;
const PERMANENT: u8 = 3;

#[derive(Default)]
struct Ui {
    answers: Mutex<VecDeque<Option<Decision>>>,
    questions: Mutex<Vec<(String, bool, String)>>,
    passwords: Mutex<Vec<String>>,
}

impl PairingUi for Ui {
    fn show_password(&self, _: &str, password: &str) {
        self.passwords.lock().unwrap().push(password.to_owned());
    }

    fn ask(&self, question: Question) -> Pin<Box<dyn Future<Output = Decision> + Send>> {
        self.questions.lock().unwrap().push((question.who, question.replaces, question.own_fingerprint));
        let answer = self.answers.lock().unwrap().pop_front().expect("no question expected");
        Box::pin(async move {
            match answer {
                Some(answer) => answer,
                None => std::future::pending().await,
            }
        })
    }
}

struct Pc {
    router: Router,
    ui: Arc<Ui>,
    allowed: Arc<KeyFolder>,
    _dir: tempfile::TempDir,
}

impl Pc {
    fn new(one_time_password: bool, auto_accept: bool, answers: impl IntoIterator<Item = Option<Decision>>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let allowed = Arc::new(KeyFolder::new(dir.path().join("allowed")));
        let ui = Arc::new(Ui { answers: Mutex::new(answers.into_iter().collect()), ..Ui::default() });
        let settings = PairingSettings { enabled: true, one_time_password, auto_accept };
        let id: Id = "K7QM-2XRD".parse().unwrap();
        let connect = ConnectService::new(settings, id, key(PERMANENT), allowed.clone(), ui.clone());
        let router =
            crate::router(NativeThread::stopped(), Arc::new(OsExecuteService), || 0.5, connect, &Switches::default());
        Self { router, ui, allowed, _dir: dir }
    }

    async fn send(&self, peer: Option<Peer>, method: Method, path: &str, body: Value) -> (u16, Value) {
        let mut request = Request::builder().method(method).uri(path).header("content-type", "application/json");
        if let Some(peer) = peer {
            request = request.extension(peer);
        }
        let request = request.body(Body::from(body.to_string())).unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    async fn post(&self, seed: u8, path: &str, body: Value) -> (u16, Value) {
        self.send(Some(peer(Some(seed), true)), Method::POST, path, body).await
    }

    async fn connect(&self) -> (u16, Value) {
        tokio::time::sleep(Duration::from_secs(1)).await;
        self.post(HUB, "/connect", json!({"name": "main-pc"})).await
    }

    /// What hotkey-hub does after the user typed `password`.
    async fn accept_with(&self, password: &str) -> (u16, Value, bool) {
        let (spake, message) = Spake::start(Role::Hub, password, &key(HUB), &key(CONNECTION));
        let (status, answer) = self.post(HUB, "/connect/password", json!({"message": hex(&message)})).await;
        assert_eq!(status, 200, "{answer}");
        let secret = spake.finish(&bytes(&answer["message"])).unwrap();
        let proof = hex(&secret.proof(Role::Hub, &key(HUB)));
        let (status, answer) = self.post(HUB, "/connect/accept", json!({"proof": proof})).await;
        let proved = answer["proof"].is_string() && {
            let permanent = PublicKey::from_pem(answer["publicKey"].as_str().unwrap()).unwrap();
            secret.is_right(Role::Remote, &permanent, &bytes(&answer["proof"]))
        };
        (status, answer, proved)
    }

    fn last_password(&self) -> String {
        self.ui.passwords.lock().unwrap().last().unwrap().clone()
    }

    fn is_paired(&self) -> bool {
        self.allowed.get("main-pc").unwrap() == Some(key(HUB))
    }
}

fn peer(seed: Option<u8>, only_pairing: bool) -> Peer {
    Peer { key: seed.map(key), own_key: key(CONNECTION), only_pairing, address: None }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn bytes(hex: &Value) -> Vec<u8> {
    let hex = hex.as_str().unwrap();
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

fn wrong(password: &str) -> String {
    if password == "000000" { "000001".to_owned() } else { "000000".to_owned() }
}

#[tokio::test(start_paused = true)]
async fn every_endpoint_except_connect_needs_a_known_key() {
    let pc = Pc::new(false, false, []);
    pc.allowed.save("main-pc", &key(HUB)).unwrap();
    let api = crate::openapi();
    let mut checked = 0;
    for (path, methods) in api["paths"].as_object().unwrap() {
        if path == "/connect" || path.starts_with("/connect/") {
            continue;
        }
        let path = path.split('/').map(|part| if part.starts_with('{') { "1" } else { part }).collect::<Vec<_>>();
        for method in methods.as_object().unwrap().keys() {
            let method = Method::from_bytes(method.to_uppercase().as_bytes()).unwrap();
            let unknown = [None, Some(peer(None, false)), Some(peer(Some(9), false)), Some(peer(Some(HUB), true))];
            for who in unknown {
                let (status, body) = pc.send(who, method.clone(), &path.join("/"), json!({})).await;
                assert_eq!(status, 401, "{method} {path:?} {body}");
            }
            checked += 1;
        }
    }
    assert!(checked > 15, "{checked}");
    assert_eq!(pc.send(Some(peer(Some(HUB), false)), Method::GET, "/app/ping", json!({})).await.0, 200);
}

#[tokio::test(start_paused = true)]
async fn by_default_the_user_accepts() {
    let pc = Pc::new(false, false, [Some(Decision::Decline), Some(Decision::Accept)]);
    assert_eq!(pc.post(HUB, "/connect/accept", json!({})).await.0, 401); // without /connect
    assert_eq!(pc.connect().await, (200, json!({"oneTimePassword": false})));
    assert_eq!(pc.post(HUB, "/connect/accept", json!({})).await.0, 403);
    assert!(!pc.is_paired());
    assert_eq!(pc.post(HUB, "/connect/accept", json!({})).await.0, 401); // one question for each attempt

    // another PC has the same name
    pc.allowed.save("main-pc", &key(9)).unwrap();
    pc.connect().await;
    let (status, answer) = pc.post(HUB, "/connect/accept", json!({})).await;
    assert_eq!((status, answer["id"].as_str()), (200, Some("K7QM-2XRD")));
    assert_eq!(answer["publicKey"], key(PERMANENT).to_pem());
    assert!(pc.is_paired());
    let who = format!("main-pc [{}]", key(HUB).fingerprint());
    let own = key(PERMANENT).fingerprint();
    assert_eq!(*pc.ui.questions.lock().unwrap(), [(who.clone(), false, own.clone()), (who, true, own)]);
}

#[tokio::test(start_paused = true)]
async fn no_answer_means_decline_and_others_wait() {
    let pc = Pc::new(false, false, [None, Some(Decision::DeclineAndTurnOff)]);
    pc.connect().await;
    let (answer, other) = tokio::join!(pc.post(HUB, "/connect/accept", json!({})), async {
        tokio::time::sleep(Duration::from_secs(30)).await;
        pc.post(9, "/connect", json!({"name": "other"})).await
    });
    assert_eq!((answer.0, other.0), (403, 409));
    assert!(!pc.is_paired());

    pc.connect().await;
    pc.post(HUB, "/connect/accept", json!({})).await;
    let (status, answer) = pc.connect().await;
    assert_eq!((status, answer["message"].as_str()), (403, Some("Pairing is turned off on this PC")));
}

#[tokio::test(start_paused = true)]
async fn a_one_time_password_is_checked_before_the_question() {
    let pc = Pc::new(true, false, [Some(Decision::Accept)]);
    assert_eq!(pc.connect().await, (200, json!({"oneTimePassword": true})));
    let password = pc.last_password();
    assert!(password.len() == 6 && password.bytes().all(|c| c.is_ascii_digit()));
    assert_eq!(pc.post(HUB, "/connect/accept", json!({})).await.0, 401);
    assert_eq!(pc.accept_with(&wrong(&password)).await.0, 401);
    assert!(pc.ui.questions.lock().unwrap().is_empty());
    let (status, _, proved) = pc.accept_with(&password).await;
    assert!(status == 200 && proved && pc.is_paired());

    // it's gone after two minutes
    pc.connect().await;
    tokio::time::sleep(Duration::from_secs(121)).await;
    assert_eq!(pc.post(HUB, "/connect/password", json!({"message": "00"})).await.0, 401);
}

#[tokio::test(start_paused = true)]
async fn the_right_password_is_enough_with_auto_accept() {
    let pc = Pc::new(true, true, []);
    pc.connect().await;
    assert_eq!(pc.post(HUB, "/connect", json!({"name": "main-pc"})).await.0, 429);
    let (status, _, proved) = pc.accept_with(&pc.last_password()).await;
    assert!(status == 200 && proved && pc.is_paired());
}

#[tokio::test(start_paused = true)]
async fn auto_accept_without_a_password_still_asks() {
    let pc = Pc::new(false, true, [Some(Decision::Decline)]);
    pc.connect().await;
    assert_eq!(pc.post(HUB, "/connect/accept", json!({})).await.0, 403);
}

#[tokio::test(start_paused = true)]
async fn guessing_turns_pairing_off() {
    let pc = Pc::new(true, true, []);
    for attempt in 0..4 {
        assert_eq!(pc.connect().await.0, 200, "{attempt}");
        let password = wrong(&pc.last_password());
        for _ in 0..if attempt == 3 { 1 } else { 3 } {
            assert_eq!(pc.accept_with(&password).await.0, 401);
        }
        // three tries for each password, even for the right one
        let (status, _) = pc.post(HUB, "/connect/password", json!({"message": "00"})).await;
        assert_eq!(status, if attempt == 3 { 403 } else { 401 });
    }
    assert_eq!(pc.connect().await.0, 403);
    assert!(!pc.is_paired());
}

#[tokio::test(start_paused = true)]
async fn names_that_could_leave_the_folder_are_refused() {
    let pc = Pc::new(false, false, []);
    for name in ["../x", "a b", "", "a\x1b[0m"] {
        assert_eq!(pc.post(HUB, "/connect", json!({"name": name})).await.0, 400, "{name}");
    }
    let (status, _) = pc.send(Some(peer(None, false)), Method::POST, "/connect", json!({"name": "a"})).await;
    assert_eq!(status, 401); // nothing to save without a key
}
