use crate::{BAD, Failure, access::secret};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

const STORE: Failure = (503, "Cannot save trusted phones. Check the local profile.");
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
#[derive(Default)]
pub struct Phones {
    path: Option<PathBuf>,
    saved: Vec<Phone>,
}
fn valid_key(key: &str) -> bool {
    // Preserve the existing v2.1.2 list for removal. Legacy keys never authorize a connection.
    ((key.len() == 130 && key.starts_with("04")) || (key.len() == 66 && key.starts_with("id")))
        && key.as_bytes()[2..].iter().all(|b| b.is_ascii_hexdigit())
}
pub fn valid_name(name: &str) -> bool {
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
    pub fn label(&self, key: &str) -> Option<String> {
        self.saved
            .iter()
            .find(|p| p.key == key)
            .map(|p| p.name.clone())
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
