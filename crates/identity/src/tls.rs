use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use rcgen::{CertificateParams, DnType, KeyPair};
use rustls::client::danger::HandshakeSignatureValid;
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ClientHello, ParsedCertificate, ResolvesServerCert, ServerConnection};
use rustls::sign::CertifiedKey;
use rustls::{DigitallySignedStruct, DistinguishedName, Error, ServerConfig, SignatureScheme};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use time::{Duration, OffsetDateTime};

use crate::key::write_new;
use crate::{PrivateKey, PublicKey};

/// hotkey-hub offers it in the handshake (ALPN), and then gets the certificate with the permanent key. Windows,
/// browsers and Postman don't know Ed25519 and get an ordinary one.
pub const HUB_PROTOCOL: &[u8] = b"hotkey-hub";

const SERVER: &str = "http-remote-pc-control";

/// `dir` has the ordinary certificate for other programs. It's only made once, so they can trust the file.
#[allow(deprecated)] // the ring provider
pub fn server_config(key: &PrivateKey, dir: &Path) -> Result<ServerConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let permanent = key.key_pair()?;
    let permanent = certified(
        CertificateDer::from_pem_slice(certificate(&permanent, SERVER, &["localhost"])?.as_bytes())?,
        PrivateKeyDer::Pkcs8(key.pkcs8().into()),
        &provider,
    )?;
    let certificates = Certificates { permanent, ordinary: ordinary(dir, &provider)? };
    let mut config = ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?
        .with_client_cert_verifier(Arc::new(AnyClient(provider)))
        .with_cert_resolver(Arc::new(certificates));
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(config)
}

/// The client has proved that it owns this key. `None` without a certificate.
pub fn client_key(connection: &ServerConnection) -> Option<PublicKey> {
    public_key(connection.peer_certificates()?.first()?).ok()
}

fn public_key(certificate: &CertificateDer<'_>) -> Result<PublicKey, Error> {
    Ok(PublicKey(ParsedCertificate::try_from(certificate)?.subject_public_key_info().to_vec()))
}

fn ordinary(dir: &Path, provider: &CryptoProvider) -> Result<Arc<CertifiedKey>> {
    let (key_path, certificate_path) = (dir.join("https.key"), dir.join("https.crt"));
    if !key_path.exists() {
        let key = KeyPair::generate()?;
        // belongs to an old key
        let _ = fs::remove_file(&certificate_path);
        write_new(&key_path, &key.serialize_pem(), true)?;
    }
    let wrong = |path: &Path| format!("Unable to load {}. Delete it to get a new one", path.display());
    if !certificate_path.exists() {
        let text = fs::read_to_string(&key_path).with_context(|| wrong(&key_path))?;
        let key = KeyPair::from_pem(&text).with_context(|| wrong(&key_path))?;
        write_new(&certificate_path, &certificate(&key, SERVER, &["localhost"])?, false)?;
    }
    let certificate = CertificateDer::from_pem_file(&certificate_path).with_context(|| wrong(&certificate_path))?;
    let key = PrivateKeyDer::from_pem_file(&key_path).with_context(|| wrong(&key_path))?;
    certified(certificate, key, provider).with_context(|| wrong(&certificate_path))
}

fn certified(
    certificate: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
    provider: &CryptoProvider,
) -> Result<Arc<CertifiedKey>> {
    Ok(Arc::new(CertifiedKey::from_der(vec![certificate], key, provider)?))
}

/// Only a wrapper of the key. Nobody who knows us looks at the name and the dates.
pub(crate) fn certificate(key: &KeyPair, name: &str, hosts: &[&str]) -> Result<String> {
    let mut params = CertificateParams::new(hosts.iter().map(|host| (*host).to_owned()).collect::<Vec<_>>())?;
    params.distinguished_name.push(DnType::CommonName, name);
    params.not_before = OffsetDateTime::now_utc() - Duration::days(1);
    params.not_after = params.not_before + Duration::days(36500);
    Ok(params.self_signed(key)?.pem())
}

#[derive(Debug)]
struct Certificates {
    permanent: Arc<CertifiedKey>,
    ordinary: Arc<CertifiedKey>,
}

impl ResolvesServerCert for Certificates {
    fn resolve(&self, client: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let is_hub = client.alpn().is_some_and(|mut protocols| protocols.any(|name| name == HUB_PROTOCOL));
        Some(if is_hub { self.permanent.clone() } else { self.ordinary.clone() })
    }
}

/// Lets everybody in, also without a certificate. But whoever shows one has to own its key, see the two signature
/// checks. Whether that key is allowed is decided for every request.
#[derive(Debug)]
struct AnyClient(Arc<CryptoProvider>);

impl ClientCertVerifier for AnyClient {
    fn client_auth_mandatory(&self) -> bool {
        false
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        public_key(certificate).map(|_| ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, certificate, signature, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, certificate, signature, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
