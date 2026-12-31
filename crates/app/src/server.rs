use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::Router;
use axum_server::accept::NoDelayAcceptor;
use axum_server::tls_rustls::{RustlsAcceptor, RustlsConfig};
use rustls::ServerConfig;
use socket2::{Domain, Socket, Type};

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

pub async fn serve(listener: TcpListener, tls: ServerConfig, router: Router) -> Result<()> {
    // without NoDelay small answers can wait 40 ms on Linux
    let acceptor = RustlsAcceptor::new(RustlsConfig::from_config(Arc::new(tls))).acceptor(NoDelayAcceptor);
    let mut server = axum_server::from_tcp(listener)?.acceptor(acceptor);
    let http = server.http_builder();
    *http = http.clone().http1_only();
    Ok(server.serve(router.into_make_service()).await?)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use mtls::CertService;
    use reqwest::{Certificate, Client, Identity};
    use serde_json::{Value, json};

    use super::*;

    /// Trusts the CA of `server`, shows the certificate from `client`.
    fn http_client(server: &Path, client: Option<&Path>) -> Client {
        let read = |dir: &Path, file: &str| fs::read(dir.join(file)).unwrap();
        let mut builder = Client::builder()
            .no_proxy()
            .tls_certs_only([Certificate::from_pem(&read(server, "ca-cert.pem")).unwrap()])
            .tls_danger_accept_invalid_hostnames(true);
        if let Some(dir) = client {
            let identity = [read(dir, "cert.pem"), read(dir, "key.pem")].concat();
            builder = builder.identity(Identity::from_pem(&identity).unwrap());
        }
        builder.build().unwrap()
    }

    #[tokio::test]
    #[allow(deprecated)] // the ring provider
    async fn answers_only_clients_with_our_certificate() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let temp = tempfile::tempdir().unwrap();
        let (ours, other) = (temp.path().join("ours"), temp.path().join("other"));
        let certs = CertService::new(ours.clone());
        certs.generate(false).unwrap();
        CertService::new(other.clone()).generate(false).unwrap();
        let ping =
            Router::new().route("/app/ping", axum::routing::get(|| async { axum::Json(json!({"status": "ok"})) }));
        let listener = listen(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(serve(listener, certs.server_config().unwrap(), ping));

        for host in ["127.0.0.1", "[::1]"] {
            let url = format!("https://{host}:{port}/app/ping");
            let response = http_client(&ours, Some(&ours.join("client"))).get(&url).send().await.unwrap();
            assert_eq!(response.version(), reqwest::Version::HTTP_11);
            let body: Value = response.json().await.unwrap();
            assert_eq!(body, json!({"status": "ok"}));
            assert!(http_client(&ours, None).get(&url).send().await.is_err());
            assert!(http_client(&ours, Some(&other.join("client"))).get(&url).send().await.is_err());
        }
    }

    #[test]
    fn a_port_is_used_once() {
        let first = listen(0).unwrap();
        let port = first.local_addr().unwrap().port();
        assert!(listen(port).unwrap_err().to_string().contains(&port.to_string()));
    }
}
