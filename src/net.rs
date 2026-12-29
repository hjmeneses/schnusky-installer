//! Descargas por HTTPS, con los certificados de Windows.

use std::io::Read;
use std::sync::LazyLock;
use std::time::Duration;

use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Una sola para todo el programa: los archivos de un pack salen por la misma conexión.
static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .https_only(true)
        .tls_config(tls)
        .user_agent(concat!("schnusky-installer/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into()
});

/// Baja `url` a memoria; falla si pesa más de `limit`. `progress` recibe los bytes que lleva.
pub fn get(url: &str, limit: u64, mut progress: impl FnMut(u64)) -> Result<Vec<u8>, String> {
    let mut response = AGENT.get(url).call().map_err(|e| e.to_string())?;
    let mut reader = response.body_mut().as_reader();
    let mut data = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(data);
        }
        data.extend_from_slice(&chunk[..n]);
        if data.len() as u64 > limit {
            return Err("too big".into());
        }
        progress(data.len() as u64);
    }
}
