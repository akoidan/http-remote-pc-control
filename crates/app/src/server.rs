use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
use std::pin::Pin;
use std::sync::Arc;

use anyhow::{Context, Result};
use api::Peer;
use axum::middleware::AddExtension;
use axum::{Extension, Router};
use axum_server::accept::{Accept, NoDelayAcceptor};
use axum_server::tls_rustls::{RustlsAcceptor, RustlsConfig};
use identity::PublicKey;
use rustls::ServerConfig;
use socket2::{Domain, Socket, Type};
use tokio::net::TcpStream;
use tokio_rustls::server::TlsStream;
use tower_layer::Layer;

/// All addresses, IPv4 and IPv6. Only IPv4 if IPv6 is turned off.
pub fn listen(port: u16) -> Result<TcpListener> {
    bind((Ipv6Addr::UNSPECIFIED, port).into())
        .or_else(|e| match e.kind() {
            io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied => Err(e),
            _ => bind((Ipv4Addr::UNSPECIFIED, port).into()),
        })
        .with_context(|| format!("Unable to listen port {port}"))
}

fn bind(address: SocketAddr) -> io::Result<TcpListener> {
    let socket = Socket::new(Domain::for_address(address), Type::STREAM, None)?;
    if address.is_ipv6() {
        socket.set_only_v6(false)?;
    }
    // On Linux a restart would fail for a minute without it. On Windows it means that two apps can share a port.
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&address.into())?;
    socket.listen(511)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

/// `key` is the permanent one that hotkey-hub sees.
pub async fn serve(listener: TcpListener, tls: ServerConfig, key: PublicKey, router: Router) -> Result<()> {
    // without NoDelay small answers can wait 40 ms on Linux
    let tls = RustlsAcceptor::new(RustlsConfig::from_config(Arc::new(tls))).acceptor(NoDelayAcceptor);
    let mut server = axum_server::from_tcp(listener)?.acceptor(PeerAcceptor { tls, key });
    let http = server.http_builder();
    *http = http.clone().http1_only();
    Ok(server.serve(router.into_make_service()).await?)
}

/// Tells every request who sent it.
#[derive(Clone)]
struct PeerAcceptor {
    tls: RustlsAcceptor<NoDelayAcceptor>,
    key: PublicKey,
}

impl<S: Send + 'static> Accept<TcpStream, S> for PeerAcceptor {
    type Stream = TlsStream<TcpStream>;
    type Service = AddExtension<<RustlsAcceptor<NoDelayAcceptor> as Accept<TcpStream, S>>::Service, Peer>;
    type Future = Pin<Box<dyn Future<Output = io::Result<(Self::Stream, Self::Service)>> + Send>>;

    fn accept(&self, stream: TcpStream, service: S) -> Self::Future {
        // an IPv4 address as people know it, not like ::ffff:192.168.1.2
        let address = stream.peer_addr().ok().map(|address| address.ip().to_canonical());
        let own_key = self.key.clone();
        let handshake = self.tls.accept(stream, service);
        Box::pin(async move {
            let (stream, service) = handshake.await?;
            let peer = Peer { key: identity::client_key(stream.get_ref().1), own_key, only_pairing: false, address };
            Ok((stream, Extension(peer).layer(service)))
        })
    }
}

#[cfg(test)]
mod tests {
    use axum::routing::get;
    use identity::{HUB_PROTOCOL, PrivateKey};
    use rcgen::{CertificateParams, KeyPair, PKCS_ECDSA_P256_SHA256, PKCS_ED25519, PublicKeyData};
    use reqwest::{Certificate, Client, Identity};

    use super::*;

    /// Shows the fingerprint of the client.
    async fn who(Extension(peer): Extension<Peer>) -> String {
        peer.key.map_or("nobody".to_owned(), |key| key.fingerprint())
    }

    fn own_certificate(algorithm: &'static rcgen::SignatureAlgorithm) -> (Identity, String) {
        let key = KeyPair::generate_for(algorithm).unwrap();
        let certificate = CertificateParams::new(vec![]).unwrap().self_signed(&key).unwrap();
        let pem = pem::encode(&pem::Pem::new("PUBLIC KEY", key.subject_public_key_info()));
        let fingerprint = PublicKey::from_pem(&pem).unwrap().fingerprint();
        (Identity::from_pem((certificate.pem() + &key.serialize_pem()).as_bytes()).unwrap(), fingerprint)
    }

    #[tokio::test]
    #[allow(deprecated)] // the ring provider
    async fn knows_the_key_of_every_client() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let temp = tempfile::tempdir().unwrap();
        let key = PrivateKey::from_seed([1; 32]);
        let tls = identity::server_config(&key, temp.path()).unwrap();
        let listener = listen(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(serve(listener, tls, key.public_key().unwrap(), Router::new().route("/who", get(who))));

        // other programs can trust the file, it has the name localhost
        let file = std::fs::read(temp.path().join("https.crt")).unwrap();
        let client = || Client::builder().no_proxy().tls_certs_only([Certificate::from_pem(&file).unwrap()]);
        let url = format!("https://localhost:{port}/who");
        let ask = async |client: Client| client.get(&url).send().await.unwrap().text().await.unwrap();
        assert_eq!(ask(client().build().unwrap()).await, "nobody");
        for algorithm in [&PKCS_ED25519, &PKCS_ECDSA_P256_SHA256] {
            let (identity, fingerprint) = own_certificate(algorithm);
            assert_eq!(ask(client().identity(identity).build().unwrap()).await, fingerprint);
        }
        let allowed = identity::KeyFolder::new(temp.path().join("allowed"));
        let files = identity::create_client("postman", temp.path(), &allowed).unwrap();
        let pem = [files.certificate, files.key].map(|path| std::fs::read(path).unwrap()).concat();
        let client = client().identity(Identity::from_pem(&pem).unwrap()).build().unwrap();
        assert_eq!(ask(client).await, allowed.get("postman").unwrap().unwrap().fingerprint());
        // the same certificate after a restart
        identity::server_config(&key, temp.path()).unwrap();
        assert_eq!(std::fs::read(temp.path().join("https.crt")).unwrap(), file);
        assert!(!HUB_PROTOCOL.is_empty());
    }

    #[test]
    fn a_port_is_used_once() {
        let first = listen(0).unwrap();
        let port = first.local_addr().unwrap().port();
        assert!(listen(port).unwrap_err().to_string().contains(&port.to_string()));
    }
}
