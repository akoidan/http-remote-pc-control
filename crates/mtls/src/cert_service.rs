use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use rustls::server::WebPkiClientVerifier;
use rustls::{RootCertStore, ServerConfig};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use tracing::{debug, info};

use crate::tls_service;

const CA_CERT_NAME: &str = "ca-cert.pem";

/// The server's own files are in `cert_dir`, the CA in `ca`, the first client in `client`.
pub struct CertService {
    cert_dir: PathBuf,
    private_key: PathBuf,
    certificate: PathBuf,
    ca_certificate: PathBuf,
    ca_root: PathBuf,
    ca_root_key: PathBuf,
    ca_root_cert: PathBuf,
}

impl CertService {
    pub fn new(cert_dir: PathBuf) -> Self {
        let ca_root = cert_dir.join("ca");
        Self {
            private_key: cert_dir.join("key.pem"),
            certificate: cert_dir.join("cert.pem"),
            ca_certificate: cert_dir.join(CA_CERT_NAME),
            ca_root_key: ca_root.join("ca-key.pem"),
            ca_root_cert: ca_root.join(CA_CERT_NAME),
            ca_root,
            cert_dir,
        }
    }

    /// Creates the CA, the server's certificate and one for a client.
    pub fn generate(&self, only_if_missing: bool) -> Result<()> {
        let ca_exists = self.check_ca_exist();
        let client_exists = self.check_client_exists();
        if only_if_missing && ca_exists && client_exists {
            info!("All certificates already exist, skipping generation");
            return Ok(());
        }
        if only_if_missing && (ca_exists || client_exists) {
            bail!("Some certificates exist but others are missing. Remove output directories");
        }
        if ca_exists || client_exists {
            bail!("Certificate files already exist. Use --if-missing to generate only if missing");
        }
        let files = [&self.ca_root_key, &self.ca_root_cert, &self.private_key, &self.certificate, &self.ca_certificate];
        if files.iter().any(|file| file.exists()) {
            bail!("Some certificates exist but others are missing. Remove {} directory", self.cert_dir.display());
        }

        info!("Generating CA certificates...");
        let ca = tls_service::ca()?;
        fs::create_dir_all(&self.ca_root).with_context(|| format!("Unable to create {}", self.ca_root.display()))?;
        write_private(&self.ca_root_key, &ca.key)?;
        write(&self.ca_root_cert, &ca.cert)?;
        info!("Created CA: {}, {}", self.ca_root_key.display(), self.ca_root_cert.display());

        info!("Generating server certificates...");
        write_client(&self.cert_dir, &ca.key, &ca.cert)?;
        info!("Created server: {}, {}", self.private_key.display(), self.certificate.display());

        info!("Generating client certificates...");
        let client = self.cert_dir.join("client");
        write_client(&client, &ca.key, &ca.cert)?;
        info!("Created client: {}, {}", client.join("key.pem").display(), client.join("cert.pem").display());
        Ok(())
    }

    /// Creates one more client certificate, signed by the existing CA.
    pub fn generate_client(&self, name: &str) -> Result<()> {
        ensure!(self.check_ca_exist(), "CA certificates not found. Generate CA first");
        let dir = self.cert_dir.join(name);
        ensure!(!dir.exists(), "Client directory '{name}' already exists");
        info!("Generating client certificate in: {}", dir.display());
        write_client(&dir, &read(&self.ca_root_key)?, &read(&self.ca_root_cert)?)?;
        info!("Created {} {}", dir.join("key.pem").display(), dir.join("cert.pem").display());
        Ok(())
    }

    /// Only clients with a certificate from our CA can connect.
    #[allow(deprecated)] // the ring provider
    pub fn server_config(&self) -> Result<ServerConfig> {
        for file in [&self.private_key, &self.certificate, &self.ca_certificate] {
            debug!("Loading {}", file.display());
            fs::metadata(file).with_context(|| format!("Error while accessing {}", file.display()))?;
        }
        let wrong = |file: &Path| format!("Unable to load {}", file.display());
        let mut roots = RootCertStore::empty();
        for cert in CertificateDer::pem_file_iter(&self.ca_certificate).with_context(|| wrong(&self.ca_certificate))? {
            roots.add(cert.with_context(|| wrong(&self.ca_certificate))?)?;
        }
        let chain = CertificateDer::pem_file_iter(&self.certificate)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .with_context(|| wrong(&self.certificate))?;
        let key = PrivateKeyDer::from_pem_file(&self.private_key).with_context(|| wrong(&self.private_key))?;

        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone()).build()?;
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_client_cert_verifier(verifier)
            .with_single_cert(chain, key)?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        info!(
            "CA cert loaded from \x1b[33m{}\x1b[39m endswith \x1b[33m{}\x1b[39m",
            self.ca_certificate.display(),
            last_characters(&read(&self.ca_certificate)?)
        );
        Ok(config)
    }

    fn check_ca_exist(&self) -> bool {
        self.ca_root_key.exists() && self.ca_root_cert.exists()
    }

    fn check_client_exists(&self) -> bool {
        [&self.cert_dir, &self.cert_dir.join("client")]
            .iter()
            .all(|dir| ["key.pem", "cert.pem", CA_CERT_NAME].iter().all(|file| dir.join(file).exists()))
    }
}

fn write_client(dir: &Path, ca_key: &str, ca_cert: &str) -> Result<()> {
    let client = tls_service::client(ca_key, ca_cert)?;
    fs::create_dir_all(dir).with_context(|| format!("Unable to create {}", dir.display()))?;
    write_private(&dir.join("key.pem"), &client.key)?;
    write(&dir.join("cert.pem"), &client.cert)?;
    write(&dir.join(CA_CERT_NAME), ca_cert)
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("Unable to read {}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<()> {
    fs::write(path, text).with_context(|| format!("Unable to write {}", path.display()))
}

/// On Linux only the user can read it.
fn write_private(path: &Path, text: &str) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .with_context(|| format!("Unable to write {}", path.display()))
}

/// Helps to see whether two PCs have the same CA.
fn last_characters(pem: &str) -> &str {
    let line = pem.lines().rev().map(str::trim).find(|line| !line.is_empty() && !line.contains("-----END"));
    let line = line.unwrap_or_default();
    line.get(line.len().saturating_sub(4)..).unwrap_or_default()
}
