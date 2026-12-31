use anyhow::Result;
use rcgen::{BasicConstraints, CertificateParams, DistinguishedName, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use time::{Duration, OffsetDateTime};

/// PEM texts.
pub struct Pair {
    pub key: String,
    pub cert: String,
}

pub fn ca() -> Result<Pair> {
    let mut params = params("Example Root CA", vec![])?;
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::DigitalSignature, KeyUsagePurpose::CrlSign];
    let key = KeyPair::generate()?;
    let cert = params.self_signed(&key)?;
    Ok(Pair { key: key.serialize_pem(), cert: cert.pem() })
}

/// For the server and for its clients.
pub fn client(ca_key: &str, ca_cert: &str) -> Result<Pair> {
    let issuer = Issuer::from_ca_cert_pem(ca_cert, KeyPair::from_pem(ca_key)?)?;
    let mut params = params("localhost", vec!["*".to_owned()])?;
    params.is_ca = IsCa::ExplicitNoCa;
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature, KeyUsagePurpose::KeyEncipherment];
    params.use_authority_key_identifier_extension = true;
    let key = KeyPair::generate()?;
    let cert = params.signed_by(&key, &issuer)?;
    Ok(Pair { key: key.serialize_pem(), cert: cert.pem() })
}

fn params(common_name: &str, alternative_names: Vec<String>) -> Result<CertificateParams> {
    let mut params = CertificateParams::new(alternative_names)?;
    params.not_before = OffsetDateTime::now_utc();
    params.not_after = params.not_before + Duration::days(3650);
    let mut name = DistinguishedName::new();
    name.push(DnType::CommonName, common_name);
    name.push(DnType::CountryName, "US");
    name.push(DnType::StateOrProvinceName, "CA");
    name.push(DnType::LocalityName, "SF");
    name.push(DnType::OrganizationName, "Example Org");
    params.distinguished_name = name;
    Ok(params)
}
