//! Loopback and private LAN use distinct listeners and access rules.
use crate::{engine::Shared, routes};
use axum::Extension;
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    io,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::Arc,
    time::Duration,
};
use tokio::{net::TcpListener, sync::Semaphore, task::AbortHandle, time::timeout};
#[derive(Clone, Default)]
pub struct UpdateDeadline(Arc<AtomicBool>);
impl UpdateDeadline {
    pub fn extend(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}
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
            url: format!("http://127.0.0.1:{port}"),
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
pub fn enable(state: Shared, port: u16) -> Result<Lan, &'static str> {
    if std::env::var("KEYFLOW_BIND_LOCAL").as_deref() == Ok("1") {
        return Err("This instance is limited to this PC.");
    }
    let ip = address().map_err(|_| "Connect to a private IPv4 network first.")?;
    let sock = std::net::TcpListener::bind((ip, port))
        .map_err(|_| "The phone access port is already in use.")?;
    sock.set_nonblocking(true)
        .map_err(|_| "Cannot start phone access.")?;
    let listener = TcpListener::from_std(sock).map_err(|_| "Cannot open the phone listener.")?;
    let generation = rand::random();
    let task = tokio::spawn(serve(listener, state, Some(generation))).abort_handle();
    Ok(Lan {
        generation,
        url: format!("http://{ip}:{port}"),
        task,
    })
}
pub async fn serve(listener: TcpListener, state: Shared, generation: Option<u64>) {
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
        if generation.is_some()
            && !(cfg!(test) && addr.ip().is_loopback())
            && !matches!(addr.ip(),std::net::IpAddr::V4(ip) if private(ip))
        {
            continue;
        }
        let deadline = UpdateDeadline::default();
        let service = TowerToHyperService::new(
            router
                .clone()
                .layer(Extension(Peer { addr, generation }))
                .layer(Extension(deadline.clone())),
        );
        tokio::spawn(async move {
            let _slot = slot;
            let mut http = http1::Builder::new();
            http.timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(5))
                .max_headers(48)
                .max_buf_size(32768)
                .keep_alive(false);
            let mut conn = std::pin::pin!(http.serve_connection(TokioIo::new(stream), service));
            // Only an authenticated desktop update can outlive the normal request limit.
            if timeout(Duration::from_secs(15), &mut conn).await.is_err()
                && generation.is_none()
                && deadline.0.load(Ordering::Relaxed)
            {
                let _ = timeout(Duration::from_secs(275), conn).await;
            }
        });
    }
}
