//! Browser pairing over a private LAN. The QR fragment never goes into an HTTP
//! request. This protects messages from passive observers, not a network that
//! replaces the initial page or script. Use trusted networks only.
use crate::{
    access::{BAD_AUTH, secret},
    *,
};
use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use std::{collections::HashSet, net::IpAddr, time::Instant};
use zeroize::Zeroizing;

pub struct Offer {
    name: String,
    browser: String,
    addr: IpAddr,
    code: String,
    nonce: String,
    ticket: String,
    created: Instant,
    approved: bool,
}
pub struct Link {
    key: Zeroizing<[u8; 32]>,
    id: String,
    created: Instant,
    used: HashSet<[u8; 12]>,
    offer: Option<Offer>,
    pub connected: Option<String>,
}
impl Default for Link {
    fn default() -> Self {
        Self {
            key: Zeroizing::new(rand::random()),
            id: secret(),
            created: Instant::now(),
            used: HashSet::new(),
            offer: None,
            connected: None,
        }
    }
}
impl Link {
    pub fn url(&self, base: &str) -> String {
        let fragment: String = self.key.iter().map(|n| format!("{n:02x}")).collect();
        format!("{base}/#kf={fragment}")
    }
    pub fn available(&self) -> bool {
        self.offer.is_none() && self.connected.is_none()
    }
    pub fn status(&self) -> Value {
        json!({"qr":self.id,"name":self.connected,"remaining":180_u64.saturating_sub(self.created.elapsed().as_secs()),
            "request":self.offer.as_ref().map(|p|json!({"name":p.name,"code":p.code,"nonce":p.nonce,"approved":p.approved}))})
    }
    pub fn expire(&mut self) {
        if self
            .offer
            .as_ref()
            .is_some_and(|o| o.created.elapsed().as_secs() >= 60)
            || (self.available() && self.created.elapsed().as_secs() >= 180)
        {
            *self = Self::default()
        }
    }
    pub fn decide(&mut self, nonce: &str, approve: bool) -> Result<(), Failure> {
        let offer = self
            .offer
            .as_mut()
            .filter(|p| p.nonce == nonce && !p.approved)
            .ok_or((409, "Pairing request expired."))?;
        if approve {
            offer.approved = true
        } else {
            *self = Self::default()
        }
        Ok(())
    }
    fn open(&mut self, bytes: &mut [u8]) -> Result<(LessSafeKey, [u8; 12], Message), Failure> {
        if bytes.len() < 28 {
            return Err(BAD);
        }
        let iv: [u8; 12] = bytes[..12].try_into().map_err(|_| BAD)?;
        if iv[0] & 128 != 0 || self.used.contains(&iv) || self.used.len() >= 20_000 {
            return Err(BAD_AUTH);
        }
        let cipher = LessSafeKey::new(
            UnboundKey::new(&CHACHA20_POLY1305, self.key.as_ref()).map_err(|_| BAD)?,
        );
        let plain = cipher
            .open_in_place(
                Nonce::assume_unique_for_key(iv),
                Aad::empty(),
                &mut bytes[12..],
            )
            .map_err(|_| BAD_AUTH)?;
        self.used.insert(iv);
        let msg = parse(plain)?;
        Ok((cipher, iv, msg))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    op: String,
    token: String,
    data: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scan {
    name: String,
    browser: String,
}

fn run(
    state: &Shared,
    mut s: std::sync::MutexGuard<'_, Server>,
    peer: Peer,
    msg: Message,
) -> Result<Response, Failure> {
    if matches!(msg.op.as_str(), "scan" | "claim" | "cancel") {
        if s.auth.paired() {
            return Err((409, "Disconnect the current controller first."));
        }
        if msg.op == "scan" {
            if !s.link.available() || s.job.busy() {
                return Err((409, "KeyFlow is busy. Try again later."));
            }
            let scan: Scan = serde_json::from_value(msg.data).map_err(|_| BAD)?;
            if !trust::valid_name(&scan.name)
                || scan.browser.len() != 64
                || !scan.browser.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(BAD);
            }
            // A browser identifier is only a label. It never grants access.
            let browser = format!("id{}", scan.browser);
            let name = s.phones.label(&browser).unwrap_or(scan.name);
            use rand::Rng;
            let code = format!("{:06}", rand::rng().random_range(0..1_000_000));
            let ticket = secret();
            s.auth.pin = None;
            s.link.offer = Some(Offer {
                name,
                browser,
                addr: peer.addr.ip(),
                code: code.clone(),
                ticket: ticket.clone(),
                nonce: secret(),
                created: Instant::now(),
                approved: false,
            });
            s.log("Phone waiting for approval");
            shell::emit("show");
            return Ok(Json(json!({"code":code,"ticket":ticket})).into_response());
        }
        let p = s
            .link
            .offer
            .as_ref()
            .filter(|p| p.ticket == msg.token && p.addr == peer.addr.ip())
            .ok_or(BAD_AUTH)?;
        if msg.op == "cancel" {
            s.link = Link::default();
            return Ok(Json(json!({"ok":true})).into_response());
        }
        if !p.approved {
            return Ok(Json(json!({"waiting":true})).into_response());
        }
        let p = s.link.offer.take().ok_or(BAD_AUTH)?;
        let token = s.auth.connect(peer);
        s.auth.attach(p.browser);
        s.link.connected = Some(p.name);
        s.log("Phone paired");
        return Ok(Json(json!({"token":token})).into_response());
    }
    if s.link.connected.is_none()
        || !matches!(
            msg.op.as_str(),
            "status" | "start" | "stop" | "pause" | "speed" | "disconnect"
        )
    {
        return Err(FORBIDDEN);
    }
    let mut h = axum::http::HeaderMap::new();
    h.insert(
        "authorization",
        format!("Bearer {}", msg.token).parse().map_err(|_| BAD)?,
    );
    if s.auth.authorize(peer, &h)? != Role::Controller {
        return Err(FORBIDDEN);
    }
    let data = serde_json::to_vec(&msg.data).map_err(|_| BAD)?;
    operate(state, s, Role::Controller, &msg.op, &data)
}

async fn exchange(state: Shared, peer: Peer, req: Request) -> Result<Response, Failure> {
    let (parts, body) = req.into_parts();
    if peer.generation.is_none()
        || header(&parts.headers, "content-type") != "application/octet-stream"
        || header(&parts.headers, "x-keyflow") != "1"
    {
        return Err(FORBIDDEN);
    }
    let mut bytes = Zeroizing::new(
        to_bytes(body, 1_251_024)
            .await
            .map_err(|_| (413, "Message too large."))?
            .to_vec(),
    );
    let (cipher, mut iv, result) = {
        let mut s = state.lock().unwrap();
        s.origin(peer, &parts.headers)?;
        s.expire();
        let (cipher, iv, msg) = s.link.open(&mut bytes)?;
        (cipher, iv, run(&state, s, peer, msg))
    };
    let response = result.unwrap_or_else(|(c, m)| error(c, m));
    let mut out = to_bytes(response.into_body(), 65536)
        .await
        .map_err(|_| BAD)?
        .to_vec();
    // The high bit separates server nonces from the matching unique request.
    iv[0] |= 128;
    cipher
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(iv), Aad::empty(), &mut out)
        .map_err(|_| BAD)?;
    Ok(([("Content-Type", "application/octet-stream")], out).into_response())
}
pub async fn endpoint(
    State(state): State<Shared>,
    Extension(peer): Extension<Peer>,
    req: Request,
) -> Response {
    exchange(state, peer, req)
        .await
        .unwrap_or_else(|(c, m)| error(c, m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn unused_and_pending_invitations_expire() {
        let mut link = Link::default();
        let first = link.id.clone();
        link.created -= Duration::from_secs(181);
        link.expire();
        assert_ne!(first, link.id);
        let second = link.id.clone();
        link.offer = Some(Offer {
            name: "Phone".into(),
            browser: secret(),
            addr: "192.168.1.5".parse().unwrap(),
            code: "123456".into(),
            nonce: "current".into(),
            ticket: secret(),
            created: Instant::now(),
            approved: false,
        });
        assert!(link.decide("stale", true).is_err());
        assert!(!link.offer.as_ref().unwrap().approved);
        link.decide("current", true).unwrap();
        assert!(link.decide("current", true).is_err());
        link.offer.as_mut().unwrap().created -= Duration::from_secs(61);
        link.expire();
        assert_ne!(second, link.id);
        assert!(link.available());
        assert!(link.decide("current", true).is_err());
    }
}
