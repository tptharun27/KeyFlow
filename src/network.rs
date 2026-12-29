//! Local HTTP and opt-in HTTPS are distinct listeners. A generation change
//! invalidates old sockets even if an accept or a handshake was in flight.
use crate::{engine::Shared, routes};
use axum::Extension;
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{
    io::{self, Read},
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    path::Path,
    sync::Arc,
    time::Duration,
};
use tokio::{net::TcpListener, sync::Semaphore, task::AbortHandle, time::timeout};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
};
use zeroize::Zeroizing;

#[derive(Clone, Copy)]
pub struct Peer {
    pub addr: SocketAddr,
    pub generation: Option<u64>,
}
pub struct Lan {
    pub generation: u64,
    pub url: String,
    task: AbortHandle,
}
impl Drop for Lan {
    fn drop(&mut self) {
        self.task.abort()
    }
}
#[cfg(test)]
impl Lan {
    pub fn test(port: u16, task: AbortHandle) -> Self {
        Self {
            generation: 1,
            url: format!("https://127.0.0.1:{port}"),
            task,
        }
    }
}
fn private(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}
fn address() -> io::Result<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0")?;
    sock.connect("10.255.255.255:1")?;
    match sock.local_addr()?.ip() {
        std::net::IpAddr::V4(ip) if private(ip) => Ok(ip),
        _ => Err(io::ErrorKind::AddrNotAvailable.into()),
    }
}
fn bounded_file(path: &Path) -> io::Result<Zeroizing<Vec<u8>>> {
    let attr = path.symlink_metadata()?;
    if !attr.is_file() || attr.len() > 65536 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = Zeroizing::new(Vec::with_capacity(65536));
    std::fs::File::open(path)?
        .take(65536)
        .read_to_end(&mut data)?;
    Ok(data)
}
pub(crate) fn tls_config(dir: &Path) -> Option<TlsAcceptor> {
    let chain = bounded_file(&dir.join("cert.pem")).ok()?;
    let key = bounded_file(&dir.join("key.pem")).ok()?;
    let certs = CertificateDer::pem_slice_iter(&chain)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let key = PrivateKeyDer::from_pem_slice(&key).ok()?;
    let provider = tokio_rustls::rustls::crypto::ring::default_provider();
    let mut conf = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .ok()?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .ok()?;
    conf.alpn_protocols = vec![b"http/1.1".to_vec()];
    Some(TlsAcceptor::from(Arc::new(conf)))
}
fn valid_name(name: &str) -> bool {
    name.len() <= 128
        && name.contains('.')
        && !name.ends_with(".localhost")
        && name.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && name
            .rsplit('.')
            .next()
            .is_some_and(|part| part.bytes().any(|b| b.is_ascii_alphabetic()))
}
pub fn enable(state: Shared, port: u16) -> Result<Lan, &'static str> {
    if std::env::var("KEYFLOW_BIND_LOCAL").as_deref() == Ok("1") {
        return Err("This instance is limited to this PC.");
    }
    let ip = address().map_err(|_| "Connect to a private IPv4 network first.")?;
    let base = std::path::PathBuf::from(
        std::env::var_os("LOCALAPPDATA").ok_or("Local profile unavailable.")?,
    );
    let dir = base.join("KeyFlow").join("tls");
    // Reuse existing certificates on upgrade without moving private keys.
    let dir = if dir.exists() {
        dir
    } else {
        base.join("KeyFlow Free").join("tls")
    };
    let tls = tls_config(&dir)
        .ok_or("Set up a matching TLS certificate and key before enabling phone access.")?;
    let host = if dir.join("host.txt").exists() {
        let bytes = bounded_file(&dir.join("host.txt")).map_err(|_| "Cannot read host.txt.")?;
        let name = std::str::from_utf8(&bytes)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !valid_name(&name) {
            return Err("Use a DNS name without a scheme, port or path in host.txt.");
        }
        name
    } else {
        ip.to_string()
    };
    let sock = std::net::TcpListener::bind((ip, port))
        .map_err(|_| "The HTTPS address is already in use.")?;
    sock.set_nonblocking(true)
        .map_err(|_| "Cannot start HTTPS.")?;
    let listener = TcpListener::from_std(sock).map_err(|_| "Cannot open the HTTPS listener.")?;
    let generation = rand::random();
    let task = tokio::spawn(serve(listener, state, Some((generation, tls)))).abort_handle();
    Ok(Lan {
        generation,
        url: format!("https://{host}:{port}"),
        task,
    })
}
pub async fn serve(listener: TcpListener, state: Shared, tls: Option<(u64, TlsAcceptor)>) {
    let slots = Arc::new(Semaphore::new(32));
    let router = routes(state);
    loop {
        let Ok((stream, addr)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let generation = tls.as_ref().map(|t| t.0);
        if tls.is_some()
            && !(cfg!(test) && addr.ip().is_loopback())
            && !matches!(addr.ip(),std::net::IpAddr::V4(ip) if private(ip))
        {
            continue;
        }
        let acceptor = tls.clone();
        let service =
            TowerToHyperService::new(router.clone().layer(Extension(Peer { addr, generation })));
        tokio::spawn(async move {
            let _slot = slot;
            let _ = timeout(Duration::from_secs(15), async move {
                let mut http = http1::Builder::new();
                http.timer(TokioTimer::new())
                    .header_read_timeout(Duration::from_secs(5))
                    .max_headers(48)
                    .max_buf_size(32768)
                    .keep_alive(false);
                if let Some((_, acceptor)) = acceptor {
                    if let Ok(Ok(io)) =
                        timeout(Duration::from_secs(5), acceptor.accept(stream)).await
                    {
                        let _ = http.serve_connection(TokioIo::new(io), service).await;
                    }
                } else {
                    let _ = http.serve_connection(TokioIo::new(stream), service).await;
                }
            })
            .await;
        });
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn host_rules() {
        assert!(super::valid_name("keyflow.home.example"));
        for s in [
            "evil/",
            "abc:def",
            "host",
            "127.0.0.1",
            "one@two.org",
            "x.localhost",
            "host..name",
        ] {
            assert!(!super::valid_name(s))
        }
    }
}
