// The link service's TLS (family_link.rs): TLS 1.3 only, with raw public
// keys (RFC 7250) on both sides, no certificates. Each computer's link key
// is an Ed25519 key of the service's own (service/link.key). Root learns
// the other computer's when the two are linked, and the service then talks
// only to the keys of peers.json: any other is refused during the
// handshake, before a message is read. Only while a code shows does the
// server let an unknown key finish its handshake, for the linking run that
// root checks (family_pairing.rs).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use aws_lc_rs::signature::KeyPair;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls13_signature_with_raw_key};
use rustls::pki_types::{
    CertificateDer, PrivateKeyDer, ServerName, SubjectPublicKeyInfoDer, UnixTime,
};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::sign::CertifiedKey;
use rustls::{DigitallySignedStruct, DistinguishedName, SignatureScheme};
use sterenn_core::parental_links;

/// An Ed25519 public key's SubjectPublicKeyInfo, before the key's 32 bytes
const SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

pub fn spki(key: &[u8; 32]) -> Vec<u8> {
    [SPKI_PREFIX.as_slice(), key].concat()
}

fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

/// The service's own key, made the first time (PKCS#8, readable by the
/// service only), and its public half for root (link.pub, hex)
pub fn own_key() -> std::io::Result<(Vec<u8>, [u8; 32])> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = parental_links::path("service/link.key");
    let pkcs8 = match std::fs::read(&path) {
        Ok(pkcs8) => pkcs8,
        Err(_) => {
            let pkcs8 = aws_lc_rs::signature::Ed25519KeyPair::generate_pkcs8(
                &aws_lc_rs::rand::SystemRandom::new(),
            )
            .map_err(|_| std::io::Error::other("no random bytes for a key"))?;
            let tmp = path.with_extension("tmp");
            let _ = std::fs::remove_file(&tmp);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp)?;
            std::io::Write::write_all(&mut file, pkcs8.as_ref())?;
            file.sync_all()?;
            std::fs::rename(&tmp, &path)?;
            pkcs8.as_ref().to_vec()
        }
    };
    let pair = aws_lc_rs::signature::Ed25519KeyPair::from_pkcs8_maybe_unchecked(&pkcs8)
        .map_err(|_| std::io::Error::other("link.key is not a key"))?;
    let public: [u8; 32] = pair
        .public_key()
        .as_ref()
        .try_into()
        .map_err(|_| std::io::Error::other("not an Ed25519 key"))?;
    let hex: String = public.iter().map(|b| format!("{b:02x}")).collect();
    let pub_path = parental_links::path("service/link.pub");
    if std::fs::read_to_string(&pub_path)
        .ok()
        .as_deref()
        .map(str::trim)
        != Some(hex.as_str())
    {
        std::fs::write(&pub_path, format!("{hex}\n"))?;
    }
    Ok((pkcs8, public))
}

/// The keys the service talks to, by their SubjectPublicKeyInfo, with the
/// link id of each, and whether a code shows now
#[derive(Debug, Default)]
pub struct Known {
    pub keys: RwLock<BTreeMap<Vec<u8>, String>>,
    pub pairing: AtomicBool,
}

impl Known {
    pub fn peer(&self, spki: &[u8]) -> Option<String> {
        self.keys.read().ok()?.get(spki).cloned()
    }

    fn allows(&self, spki: &[u8]) -> bool {
        self.pairing.load(Ordering::SeqCst) || self.peer(spki).is_some()
    }
}

/// The client side's check of the server: the key expected, or any while
/// linking (root's run proves who it is)
#[derive(Debug)]
struct ServerKey {
    expected: Option<Vec<u8>>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for ServerKey {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        match &self.expected {
            Some(expected)
                if intermediates.is_empty() && expected.as_slice() == end_entity.as_ref() =>
            {
                Ok(ServerCertVerified::assertion())
            }
            None if intermediates.is_empty() => Ok(ServerCertVerified::assertion()),
            _ => Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            )),
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3 only".to_owned()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature_with_raw_key(
            message,
            &SubjectPublicKeyInfoDer::from(cert.as_ref()),
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

/// The server side's check of the client: a known key, or any while a
/// code shows
#[derive(Debug)]
struct ClientKey {
    known: Arc<Known>,
    provider: Arc<CryptoProvider>,
}

impl ClientCertVerifier for ClientKey {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        if intermediates.is_empty() && self.known.allows(end_entity.as_ref()) {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3 only".to_owned()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature_with_raw_key(
            message,
            &SubjectPublicKeyInfoDer::from(cert.as_ref()),
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

/// The service's TLS settings
pub struct Tls {
    key: Arc<CertifiedKey>,
    pub known: Arc<Known>,
    pub acceptor: tokio_rustls::TlsAcceptor,
}

impl Tls {
    pub fn new(pkcs8: Vec<u8>, public: &[u8; 32], known: Arc<Known>) -> Result<Tls, rustls::Error> {
        let provider = provider();
        let signing = provider
            .key_provider
            .load_private_key(PrivateKeyDer::Pkcs8(pkcs8.into()))?;
        let key = Arc::new(CertifiedKey::new(
            vec![CertificateDer::from(spki(public))],
            signing,
        ));
        let mut server = rustls::ServerConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_client_cert_verifier(Arc::new(ClientKey {
                known: known.clone(),
                provider,
            }))
            .with_cert_resolver(Arc::new(
                rustls::server::AlwaysResolvesServerRawPublicKeys::new(key.clone()),
            ));
        // No connection takes up an earlier one: each goes through ClientKey
        server.send_tls13_tickets = 0;
        server.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
        Ok(Tls {
            key,
            known,
            acceptor: tokio_rustls::TlsAcceptor::from(Arc::new(server)),
        })
    }

    /// A client that expects this server key (None: any, to link)
    pub fn connector(
        &self,
        expected: Option<Vec<u8>>,
    ) -> Result<tokio_rustls::TlsConnector, rustls::Error> {
        let provider = provider();
        let mut client = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(ServerKey { expected, provider }))
            .with_client_cert_resolver(Arc::new(
                rustls::client::AlwaysResolvesClientRawPublicKeys::new(self.key.clone()),
            ));
        // (no name is sent: the keys say who is who)
        client.enable_sni = false;
        Ok(tokio_rustls::TlsConnector::from(Arc::new(client)))
    }
}

/// The other computer refused this one's key: it no longer knows it
/// (unlinked there). With TLS 1.3 the client learns it only after its
/// handshake, from the first read
pub fn refused_by_peer(error: &std::io::Error) -> bool {
    use rustls::AlertDescription::{BadCertificate, UnknownCA};
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<rustls::Error>())
        .is_some_and(|error| {
            matches!(
                error,
                rustls::Error::AlertReceived(UnknownCA | BadCertificate)
            )
        })
}

/// The name a client gives the server: none of its business, the keys say
/// who is who
#[allow(clippy::expect_used, reason = "a valid name, whatever happens")]
pub fn server_name() -> ServerName<'static> {
    ServerName::try_from("sterenn-family-link").expect("a name")
}

#[cfg(test)]
#[path = "family_link_tls_tests.rs"]
mod tests;
