use crate::{
    BAD, Failure,
    access::{LIMITED, secret},
    network::Peer,
};
use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, net::IpAddr, path::PathBuf, time::Instant};

const STORE: Failure = (503, "Cannot save trusted phones. Check the local profile.");
const UNKNOWN: Failure = (401, "This browser could not reconnect. Use a new PIN.");

#[derive(Clone, Serialize, Deserialize)]
struct Phone {
    id: String,
    name: String,
    key: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enrollment {
    session: String,
    name: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Removal {
    id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    key: String,
    signature: String,
    nonce: String,
}

#[derive(Default)]
pub struct Phones {
    path: Option<PathBuf>,
    saved: Vec<Phone>,
    pending: HashMap<String, (Instant, IpAddr)>,
}

fn decode(value: &str, size: usize) -> Option<Vec<u8>> {
    if value.len() != size * 2 || !value.is_ascii() {
        return None;
    }
    (0..size)
        .map(|i| u8::from_str_radix(&value[2 * i..2 * i + 2], 16).ok())
        .collect()
}
fn valid_key(key: &str) -> bool {
    key.starts_with("04")
        && key
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
        && key.len() == 130
}
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 32
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-'()".contains(c))
}
impl Phones {
    pub fn load(path: PathBuf) -> Self {
        let saved = match fs::metadata(&path) {
            Ok(m) if m.is_file() && m.len() <= 16384 => {
                let Some(list) = fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Vec<Phone>>(&b).ok())
                    .filter(|l| {
                        l.len() <= 12
                            && l.iter().all(|p| {
                                valid_key(&p.key) && valid_name(&p.name) && p.id.len() == 64
                            })
                    })
                else {
                    return Self::default();
                };
                list
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            _ => return Self::default(),
        };
        Self {
            path: Some(path),
            saved,
            ..Self::default()
        }
    }
    fn save(&mut self, list: Vec<Phone>) -> Result<(), Failure> {
        let path = self.path.as_ref().ok_or(STORE)?;
        fs::create_dir_all(path.parent().ok_or(STORE)?).map_err(|_| STORE)?;
        let temp = path.with_extension(secret());
        fs::write(&temp, serde_json::to_vec(&list).map_err(|_| STORE)?).map_err(|_| STORE)?;
        if fs::rename(&temp, path).is_err() {
            let _ = fs::remove_file(temp);
            return Err(STORE);
        }
        self.saved = list;
        self.clear_challenges();
        Ok(())
    }
    pub fn status(&self, active: Option<&(String, String)>) -> Value {
        let saved:Vec<_>=self.saved.iter().map(|p|json!({
            "id":p.id,"name":p.name,"code":&p.key[2..10],"active":active.is_some_and(|(_,k)|k==&p.key)
        })).collect();
        json!({"saved":saved,"ready":self.path.is_some(),"current":active.map(|(session,key)|json!({"session":session,"code":&key[2..10]}))})
    }
    pub fn add(
        &mut self,
        (session, key): (String, String),
        request: Enrollment,
    ) -> Result<(), Failure> {
        if request.session != session {
            return Err((409, "The paired phone changed. Try again."));
        }
        let name = request.name.trim();
        if !valid_name(name) {
            return Err((
                400,
                "Use up to 32 letters, numbers, spaces or simple punctuation.",
            ));
        }
        if self.saved.len() >= 12
            || self
                .saved
                .iter()
                .any(|p| p.key == key || p.name.to_lowercase() == name.to_lowercase())
        {
            return Err((
                409,
                "Choose a unique name or remove a saved phone first. Limit 12.",
            ));
        }
        let mut list = self.saved.clone();
        list.push(Phone {
            id: secret(),
            key,
            name: name.into(),
        });
        self.save(list)
    }
    pub fn remove(&mut self, request: Removal) -> Result<String, Failure> {
        let mut list = self.saved.clone();
        let index = list.iter().position(|p| p.id == request.id).ok_or(BAD)?;
        let key = list.remove(index).key;
        self.save(list)?;
        Ok(key)
    }
    pub fn clear_challenges(&mut self) {
        self.pending.clear()
    }
    pub fn challenge(&mut self, peer: Peer) -> Result<String, Failure> {
        self.pending
            .retain(|_, (issued, _)| issued.elapsed().as_secs() < 30);
        let ip = peer.addr.ip();
        if self.pending.len() >= 64
            || self
                .pending
                .values()
                .filter(|(_, addr)| *addr == ip)
                .count()
                >= 5
        {
            return Err(LIMITED);
        }
        let nonce = secret();
        self.pending.insert(nonce.clone(), (Instant::now(), ip));
        Ok(nonce)
    }
    pub fn verify(
        &mut self,
        peer: Peer,
        proof: Proof,
        require_saved: bool,
    ) -> Result<String, Failure> {
        let (issued, ip) = self.pending.remove(&proof.nonce).ok_or(UNKNOWN)?;
        if issued.elapsed().as_secs() >= 30
            || ip != peer.addr.ip()
            || !valid_key(&proof.key)
            || (require_saved && !self.saved.iter().any(|p| p.key == proof.key))
        {
            return Err(UNKNOWN);
        }
        let public = decode(&proof.key, 65).ok_or(UNKNOWN)?;
        let sig = decode(&proof.signature, 64).ok_or(UNKNOWN)?;
        let message = format!("KeyFlow reconnect v1:{}", proof.nonce);
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public)
            .verify(message.as_bytes(), &sig)
            .map_err(|_| UNKNOWN)?;
        Ok(proof.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enrollment_binds_session_and_persists_removal() {
        let path = std::env::temp_dir().join(format!("keyflow-{}.json", secret()));
        let key = format!("04{}{}", secret(), secret());
        let mut store = Phones::load(path.clone());
        let active = ("paired".into(), key.clone());
        let request = |session: &str, name: &str| Enrollment {
            session: session.into(),
            name: name.into(),
        };
        assert!(
            store
                .add(active.clone(), request("stale", "Pixel"))
                .is_err()
        );
        assert!(
            store
                .add(active.clone(), request("paired", "<img>"))
                .is_err()
        );
        assert!(!path.exists());
        store
            .add(active.clone(), request("paired", "Pixel"))
            .unwrap();
        assert!(
            store
                .add(active.clone(), request("paired", "Duplicate"))
                .is_err()
        );
        let mut restored = Phones::load(path.clone());
        let view = restored.status(Some(&active));
        assert_eq!(view["saved"][0]["active"], true);
        assert_eq!(view["saved"][0]["name"], "Pixel");
        assert!(!view.to_string().contains(&key));
        let id = restored.saved[0].id.clone();
        assert_eq!(restored.remove(Removal { id }).unwrap(), key);
        assert!(Phones::load(path.clone()).saved.is_empty());
        fs::remove_file(path).unwrap();
    }
}
