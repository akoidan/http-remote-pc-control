use std::fs;

use mtls::CertService;

#[test]
fn generates_all_certificates_once() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("certs");
    let certs = CertService::new(dir.clone());
    assert!(certs.server_config().is_err());
    certs.generate(false).unwrap();
    for file in ["ca/ca-key.pem", "ca/ca-cert.pem", "key.pem", "cert.pem", "ca-cert.pem"] {
        assert!(dir.join(file).exists(), "{file}");
    }
    let client = |file: &str| fs::read_to_string(dir.join("client").join(file)).unwrap();
    assert_eq!(client("ca-cert.pem"), fs::read_to_string(dir.join("ca/ca-cert.pem")).unwrap());
    assert_ne!(client("key.pem"), fs::read_to_string(dir.join("key.pem")).unwrap());
    certs.server_config().unwrap();

    let key = client("key.pem");
    certs.generate(true).unwrap();
    assert!(certs.generate(false).unwrap_err().to_string().contains("already exist"));
    assert_eq!(client("key.pem"), key);
}

#[test]
fn refuses_to_replace_incomplete_certificates() {
    let temp = tempfile::tempdir().unwrap();
    let certs = CertService::new(temp.path().to_owned());
    fs::write(temp.path().join("key.pem"), "old").unwrap();
    for only_if_missing in [true, false] {
        assert!(certs.generate(only_if_missing).unwrap_err().to_string().contains("others are missing"));
    }
    assert_eq!(fs::read_to_string(temp.path().join("key.pem")).unwrap(), "old");
}

#[test]
fn generates_more_clients() {
    let temp = tempfile::tempdir().unwrap();
    let certs = CertService::new(temp.path().to_owned());
    assert!(certs.generate_client("msi").unwrap_err().to_string().contains("CA certificates not found"));
    certs.generate(false).unwrap();
    certs.generate_client("msi").unwrap();
    assert!(temp.path().join("msi/cert.pem").exists());
    assert!(certs.generate_client("msi").unwrap_err().to_string().contains("'msi' already exists"));
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_private_keys() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    CertService::new(temp.path().to_owned()).generate(false).unwrap();
    for file in ["key.pem", "ca/ca-key.pem", "client/key.pem"] {
        assert_eq!(fs::metadata(temp.path().join(file)).unwrap().permissions().mode() & 0o777, 0o600, "{file}");
    }
}
