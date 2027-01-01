use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use api::{ConnectService, Peer};
use axum::{Extension, Router};
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use identity::{Id, KeyFolder, PrivateKey, PublicKey};
use iroh::endpoint::{Connection, Incoming, presets};
use iroh::{Endpoint, SecretKey, TransportAddr};
use tracing::{debug, error, info, warn};

/// HTTP/1.1, every request has its own stream.
const PROTOCOL: &[u8] = b"http-remote-pc-control/1";

/// The same endpoints as over HTTPS. Problems only affect iroh, so they are logged and the app keeps running.
pub async fn serve(
    key: PrivateKey,
    id: Id,
    port: u16,
    router: Router,
    connect: ConnectService,
    allowed: Arc<KeyFolder>,
) {
    let commands = serve_commands(&key, port, router.clone(), allowed);
    let pairing = async {
        tokio::select! {
            result = serve_pairing(&id, router) => result,
            // then this PC can't even be found by its ID
            () = connect.wait_until_off() => Ok(()),
        }
    };
    for result in <[_; 2]>::from(tokio::join!(commands, pairing)) {
        if let Err(e) = result {
            error!("iroh doesn't work, PCs can only connect by address: {e:#}");
        }
    }
}

async fn serve_commands(key: &PrivateKey, port: u16, router: Router, allowed: Arc<KeyFolder>) -> Result<()> {
    let own_key = key.public_key()?;
    let builder = || Endpoint::builder(presets::N0).secret_key(secret(key)).alpns(vec![PROTOCOL.to_vec()]);
    let endpoint = match builder().bind_addr((Ipv4Addr::UNSPECIFIED, port))?.bind().await {
        Ok(endpoint) => endpoint,
        Err(e) => {
            warn!("Unable to use UDP port {port} for iroh, using another one: {e}");
            builder().bind().await?
        }
    };
    let online = endpoint.clone();
    tokio::spawn(async move {
        match tokio::time::timeout(Duration::from_secs(20), online.online()).await {
            Ok(()) => info!("Ready for connections from other networks (iroh)"),
            Err(_) => warn!("iroh's servers don't answer. PCs can only connect by address"),
        }
    });
    while let Some(incoming) = endpoint.accept().await {
        let (router, allowed, own_key) = (router.clone(), allowed.clone(), own_key.clone());
        tokio::spawn(async move {
            let Some(connection) = handshake(incoming).await else { return };
            let name = allowed.name_of(&client_key(&connection)).ok().flatten();
            if let Some(name) = &name {
                tokio::spawn(log_ways(name.clone(), connection.clone()));
            }
            requests(&connection, own_key, false, router).await;
            if let Some(name) = name {
                info!("{name} disconnected (iroh)");
            }
        });
    }
    Ok(())
}

/// Under the key of the ID, which everybody can calculate.
async fn serve_pairing(id: &Id, router: Router) -> Result<()> {
    let key = id.key()?;
    let own_key = key.public_key()?;
    let endpoint =
        Endpoint::builder(presets::N0).secret_key(secret(&key)).alpns(vec![PROTOCOL.to_vec()]).bind().await?;
    while let Some(incoming) = endpoint.accept().await {
        let (router, own_key) = (router.clone(), own_key.clone());
        tokio::spawn(async move {
            if let Some(connection) = handshake(incoming).await {
                requests(&connection, own_key, true, router).await;
            }
        });
    }
    Ok(())
}

async fn handshake(incoming: Incoming) -> Option<Connection> {
    match incoming.await {
        Ok(connection) => Some(connection),
        Err(e) => {
            debug!("iroh connection failed: {e}");
            None
        }
    }
}

/// Until the client is gone.
async fn requests(connection: &Connection, own_key: PublicKey, only_pairing: bool, router: Router) {
    let peer = Peer { key: Some(client_key(connection)), own_key, only_pairing, address: None };
    let router = router.layer(Extension(peer));
    while let Ok((send, receive)) = connection.accept_bi().await {
        let service = TowerToHyperService::new(router.clone());
        tokio::spawn(async move {
            let stream = TokioIo::new(tokio::io::join(receive, send));
            if let Err(e) = hyper::server::conn::http1::Builder::new().serve_connection(stream, service).await {
                debug!("iroh request failed: {e}");
            }
        });
    }
}

fn client_key(connection: &Connection) -> PublicKey {
    PublicKey::from_ed25519(connection.remote_id().as_bytes())
}

fn secret(key: &PrivateKey) -> SecretKey {
    SecretKey::from_bytes(key.seed())
}

/// One line when a PC connects, and when it starts to use another way.
async fn log_ways(name: String, connection: Connection) {
    let mut last = None;
    while connection.close_reason().is_none() {
        let selected = connection.paths().iter().find(|path| path.is_selected()).map(|path| path.remote_addr().clone());
        if selected.is_some() && selected != last {
            match &selected {
                Some(TransportAddr::Ip(address)) => {
                    info!("{name} connected directly from {} (iroh)", address.ip().to_canonical());
                }
                _ => info!("{name} connected through the relay (iroh)"),
            }
            last = selected;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}
