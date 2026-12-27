//! A Cast receiver presents its own certificate. Inspect it only when tapped.
//! Bind accepted connections to that fingerprint and verify handshake signatures.

use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};

use anyhow::{Result, ensure};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{ring, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, Error, SignatureScheme, StreamOwned};
use sha2::{Digest, Sha256};

use super::{Speaker, TIMEOUT, Tls, lock};

type Print = [u8; 32];

static CHOSEN: Mutex<Option<(Speaker, Print)>> = Mutex::new(None);

pub fn forget() {
    *lock(&CHOSEN) = None;
}

pub fn choose(device: Speaker, print: Print) {
    *lock(&CHOSEN) = Some((device, print));
}

#[derive(Debug)]
struct Identity {
    accepted: Option<Print>,
    offered: Mutex<Option<Print>>,
}

impl ServerCertVerifier for Identity {
    fn verify_server_cert(&self, leaf: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime)
        -> Result<ServerCertVerified, Error>
    {
        let print: Print = Sha256::digest(leaf.as_ref()).into();
        *lock(&self.offered) = Some(print);
        if self.accepted == Some(print) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer))
        }
    }

    fn verify_tls12_signature(&self, msg: &[u8], cert: &CertificateDer<'_>, sig: &DigitallySignedStruct)
        -> Result<HandshakeSignatureValid, Error>
    {
        verify_tls12_signature(msg, cert, sig, &ring::default_provider().signature_verification_algorithms)
    }

    fn verify_tls13_signature(&self, msg: &[u8], cert: &CertificateDer<'_>, sig: &DigitallySignedStruct)
        -> Result<HandshakeSignatureValid, Error>
    {
        verify_tls13_signature(msg, cert, sig, &ring::default_provider().signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        ring::default_provider().signature_verification_algorithms.supported_schemes()
    }
}

fn handshake(tcp: TcpStream, addr: SocketAddr, who: Arc<Identity>) -> Result<Tls> {
    let config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .dangerous().with_custom_certificate_verifier(who)
        .with_no_client_auth();
    let conn = ClientConnection::new(Arc::new(config), ServerName::IpAddress(addr.ip().into()))?;
    let mut tls = StreamOwned::new(conn, tcp);
    tls.conn.complete_io(&mut tls.sock)?;
    Ok(tls)
}

/// Reject this first handshake, retaining only the offered fingerprint for review.
pub fn inspect(device: &Speaker) -> Result<Print> {
    let who = Arc::new(Identity { accepted: None, offered: Mutex::new(None) });
    let tcp = TcpStream::connect_timeout(&device.addr, TIMEOUT)?;
    tcp.set_read_timeout(Some(TIMEOUT))?;
    tcp.set_write_timeout(Some(TIMEOUT))?;
    let _ = handshake(tcp, device.addr, who.clone());
    let print = *lock(&who.offered);
    print.ok_or_else(|| anyhow::anyhow!("no Cast certificate"))
}

pub(super) fn connect(tcp: TcpStream, addr: SocketAddr) -> Result<Tls> {
    let (device, print) = lock(&CHOSEN).clone().ok_or_else(|| anyhow::anyhow!("select the Cast receiver first"))?;
    ensure!(device.addr == addr && super::ALLOWED.load(std::sync::atomic::Ordering::Relaxed), "Cast receiver changed");
    handshake(tcp, addr, Arc::new(Identity { accepted: Some(print), offered: Mutex::new(None) }))
}
