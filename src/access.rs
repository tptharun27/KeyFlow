use crate::{Server, engine, network::Peer};
use axum::http::HeaderMap;
use rand::Rng;
use std::{collections::HashMap, net::IpAddr, time::Instant};
use subtle::ConstantTimeEq;

pub type Failure = (u16, &'static str);
pub const BAD_AUTH: Failure = (401, "Pair again with a fresh PIN from the dashboard.");
pub const LIMITED: Failure = (429, "Too many requests. Wait before trying again.");
pub fn secret() -> String {
    format!(
        "{:032x}{:032x}",
        rand::random::<u128>(),
        rand::random::<u128>()
    )
}
pub fn header<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
    let mut values = h.get_all(k).iter();
    let first = values
        .next()
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if values.next().is_some() { "" } else { first }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Desktop,
    Controller,
}
struct Session {
    token: String,
    device: Option<(String, String)>,
    ip: IpAddr,
    issued: Instant,
    active: Instant,
}
struct Window {
    since: Instant,
    requests: usize,
}
impl Window {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            requests: 0,
        }
    }
    fn take(&mut self, limit: usize, seconds: u64) -> bool {
        if self.since.elapsed().as_secs() >= seconds {
            *self = Self::new()
        }
        if self.requests >= limit {
            return false;
        }
        self.requests += 1;
        true
    }
}
pub struct Access {
    pub admin: String,
    pub pin: Option<(String, Instant)>,
    session: Option<Session>,
    clients: HashMap<IpAddr, Window>,
    attempts: Window,
    commands: Window,
    starts: Window,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifetime_and_peer_binding() {
        let peer = Peer {
            addr: "127.0.0.1:8765".parse().unwrap(),
            generation: None,
        };
        let mut a = Access::new();
        a.issue();
        let pin = a.pin.as_ref().unwrap().0.clone();
        let mut h = HeaderMap::new();
        h.insert(
            "authorization",
            format!("Bearer {}", a.pair(peer, &pin).unwrap())
                .parse()
                .unwrap(),
        );
        let mut other = peer;
        other.addr = "192.168.1.2:8000".parse().unwrap();
        assert!(a.authorize(other, &h).is_err());
        assert!(a.authorize(peer, &h).is_ok());
        a.session.as_mut().unwrap().active -= std::time::Duration::from_secs(601);
        assert!(a.authorize(peer, &h).is_err());
        a.session.as_mut().unwrap().active = Instant::now();
        a.session.as_mut().unwrap().issued -= std::time::Duration::from_secs(1801);
        assert!(a.authorize(peer, &h).is_err())
    }
}
impl Access {
    pub fn new() -> Self {
        Self {
            admin: secret(),
            pin: None,
            session: None,
            clients: HashMap::new(),
            attempts: Window::new(),
            commands: Window::new(),
            starts: Window::new(),
        }
    }
    pub fn revoke(&mut self) {
        self.session = None;
        self.pin = None;
    }
    pub fn issue(&mut self) {
        self.revoke();
        self.pin = Some((
            format!("{:06}", rand::rng().random_range(0..1_000_000)),
            Instant::now(),
        ));
        self.attempts = Window::new();
    }
    pub fn paired(&self) -> bool {
        self.session.is_some()
    }
    pub fn device(&self) -> Option<&(String, String)> {
        self.session.as_ref()?.device.as_ref()
    }
    pub fn attach(&mut self, key: String) {
        if let Some(s) = &mut self.session {
            s.device = Some((secret(), key));
        }
    }
    pub fn expired(&self) -> bool {
        self.session.as_ref().is_some_and(|s| {
            s.issued.elapsed().as_secs() >= 1800 || s.active.elapsed().as_secs() >= 600
        })
    }
    pub fn pair(&mut self, peer: Peer, pin: &str) -> Result<String, Failure> {
        if !self.attempts.take(5, 180) {
            self.pin = None;
            return Err(LIMITED);
        }
        let Some((value, issued)) = &self.pin else {
            return Err(BAD_AUTH);
        };
        if issued.elapsed().as_secs() >= 180 || !bool::from(value.as_bytes().ct_eq(pin.as_bytes()))
        {
            if self.attempts.requests >= 5 {
                self.pin = None
            }
            return Err(BAD_AUTH);
        }
        Ok(self.connect(peer))
    }
    pub fn connect(&mut self, peer: Peer) -> String {
        let token = secret();
        self.pin = None;
        self.session = Some(Session {
            token: token.clone(),
            device: None,
            ip: peer.addr.ip(),
            issued: Instant::now(),
            active: Instant::now(),
        });
        self.commands = Window::new();
        token
    }
    pub fn authorize(&self, p: Peer, h: &HeaderMap) -> Result<Role, Failure> {
        let desktop = header(h, "x-desktop");
        if p.generation.is_none()
            && p.addr.ip().is_loopback()
            && bool::from(desktop.as_bytes().ct_eq(self.admin.as_bytes()))
        {
            return Ok(Role::Desktop);
        }
        let token = header(h, "authorization")
            .strip_prefix("Bearer ")
            .ok_or(BAD_AUTH)?;
        if !self.expired()
            && self.session.as_ref().is_some_and(|s| {
                s.ip == p.addr.ip() && bool::from(token.as_bytes().ct_eq(s.token.as_bytes()))
            })
        {
            return Ok(Role::Controller);
        }
        Err(BAD_AUTH)
    }
    pub fn budget(&mut self, p: Peer) -> Result<(), Failure> {
        self.clients.retain(|_, w| w.since.elapsed().as_secs() < 60);
        if self.clients.len() >= 256 && !self.clients.contains_key(&p.addr.ip()) {
            return Err(LIMITED);
        }
        if self
            .clients
            .entry(p.addr.ip())
            .or_insert_with(Window::new)
            .take(540, 60)
        {
            Ok(())
        } else {
            Err(LIMITED)
        }
    }
    pub fn action(&mut self, role: Role, op: &str) -> Result<(), Failure> {
        if op == "start" && !self.starts.take(10, 60) {
            return Err(LIMITED);
        }
        if role == Role::Controller && op != "status" {
            if !matches!(op, "stop" | "disconnect") && !self.commands.take(90, 60) {
                return Err(LIMITED);
            }
            if let Some(session) = &mut self.session {
                session.active = Instant::now()
            }
        }
        Ok(())
    }
}
impl Server {
    pub fn revoke(&mut self) {
        self.auth.revoke();
        self.phones.clear_challenges();
        self.pending = None;
        if self.external_job {
            engine::stop(self, "Controller disconnected");
            self.external_job = false
        }
    }
    pub fn expire(&mut self) {
        if self.auth.expired() {
            self.revoke();
            self.log("Controller session expired")
        }
        if self
            .auth
            .pin
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs() >= 180)
        {
            self.auth.pin = None
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.since.elapsed().as_secs() >= 60)
        {
            self.pending = None;
            self.log("Typing request expired")
        }
    }
    pub fn origin(&self, p: Peer, h: &HeaderMap) -> Result<(), Failure> {
        let origin = match p.generation {
            None if p.addr.ip().is_loopback() => self.local_url(),
            Some(g) if self.lan.as_ref().is_some_and(|l| l.generation == g) => self.url(),
            _ => return Err((403, "Connection unavailable.")),
        };
        let authority = origin.split_once("://").unwrap().1;
        if header(h, "host") != authority
            || (h.contains_key("origin") && header(h, "origin") != origin)
            || (h.contains_key("sec-fetch-site")
                && !matches!(header(h, "sec-fetch-site"), "same-origin" | "none"))
        {
            return Err((403, "Open the address shown on the dashboard."));
        }
        Ok(())
    }
}
