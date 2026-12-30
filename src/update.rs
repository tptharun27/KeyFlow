use crate::{Failure, engine::Shared};
use reqwest::{Client, redirect::Policy};
use ring::{digest, signature};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const REPO: &str = "tptharun27/KeyFlow";
const NETWORK: Failure = (
    502,
    "Could not reach GitHub. Check your internet connection and retry.",
);
const INVALID: Failure = (
    422,
    "The release could not be verified. Nothing was installed.",
);
const BUSY: Failure = (
    409,
    "Finish typing and disconnect your controller before installing.",
);
static CHECKING: AtomicBool = AtomicBool::new(false);
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        CHECKING.store(false, Ordering::Release);
    }
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    digest: Option<String>,
    size: usize,
    browser_download_url: String,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

fn version(s: &str) -> Option<[u32; 3]> {
    let parts = s
        .split('.')
        .map(|n| n.parse().ok())
        .collect::<Option<Vec<_>>>()?;
    let v: [u32; 3] = parts.try_into().ok()?;
    (format!("{}.{}.{}", v[0], v[1], v[2]) == s).then_some(v)
}

async fn get(client: &Client, url: &str, limit: usize) -> Result<Vec<u8>, Failure> {
    let mut r = client
        .get(url)
        .send()
        .await
        .map_err(|_| NETWORK)?
        .error_for_status()
        .map_err(|_| NETWORK)?;
    if r.content_length().is_some_and(|n| n > limit as u64) {
        return Err(INVALID);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| NETWORK)? {
        if bytes.len() + chunk.len() > limit {
            return Err(INVALID);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

impl Release {
    fn asset(&self, name: &str, max: usize) -> Result<&Asset, Failure> {
        let expected = format!(
            "https://github.com/{REPO}/releases/download/{}/{name}",
            self.tag_name
        );
        self.assets
            .iter()
            .find(|a| {
                a.name == name
                    && a.browser_download_url == expected
                    && a.size > 0
                    && a.size <= max
                    && a.digest
                        .as_ref()
                        .is_some_and(|d| d.len() == 71 && d.starts_with("sha256:"))
            })
            .ok_or(INVALID)
    }
}
async fn download(client: &Client, asset: &Asset) -> Result<Vec<u8>, Failure> {
    let bytes = get(client, &asset.browser_download_url, asset.size).await?;
    let sum: String = digest::digest(&digest::SHA256, &bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if bytes.len() != asset.size || asset.digest.as_deref() != Some(&format!("sha256:{sum}")) {
        return Err(INVALID);
    }
    Ok(bytes)
}
fn verify(name: &str, bytes: &[u8], sig: &[u8]) -> Result<(), Failure> {
    let key = signature::UnparsedPublicKey::new(
        &signature::ECDSA_P256_SHA256_FIXED,
        include_bytes!("../assets/publisher.bin"),
    );
    key.verify(&[name.as_bytes(), bytes].concat(), sig)
        .map_err(|_| INVALID)
}
pub async fn run(state: Shared, install: Option<String>) -> Result<Value, Failure> {
    if CHECKING.swap(true, Ordering::AcqRel) {
        return Err((409, "An update check is already running."));
    }
    let _guard = Guard;
    let client = Client::builder()
        .https_only(true)
        .user_agent("KeyFlow/3")
        .redirect(Policy::custom(|a| {
            if a.previous().len() < 4
                && a.url().scheme() == "https"
                && matches!(
                    a.url().host_str(),
                    Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
                )
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|_| NETWORK)?;
    let raw = get(
        &client,
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        1_000_000,
    )
    .await?;
    let release: Release = serde_json::from_slice(&raw).map_err(|_| INVALID)?;
    if release.draft || release.prerelease {
        return Err(INVALID);
    }
    let latest = release.tag_name.strip_prefix('v').ok_or(INVALID)?;
    if version(latest).ok_or(INVALID)? <= version(env!("CARGO_PKG_VERSION")).unwrap() {
        return Ok(json!({"available":false}));
    }
    let name = format!("KeyFlow-{latest}-Windows-x64-Setup.exe");
    let setup = release.asset(&name, 128 * 1024 * 1024)?;
    let signature = release.asset(&format!("{name}.sig"), 64)?;
    let Some(v) = install else {
        return Ok(json!({"available":true,"version":latest}));
    };
    if v != latest {
        return Err(INVALID);
    }
    {
        let s = state.lock().unwrap();
        if s.job.busy() || s.auth.paired() {
            return Err(BUSY);
        }
    }
    let sig = download(&client, signature).await?;
    let data = download(&client, setup).await?;
    verify(&name, &data, &sig)?;
    let dir = std::env::temp_dir().join(format!("KeyFlow-{}", crate::access::secret()));
    let io = (500, "Cannot launch the verified installer.");
    std::fs::create_dir(&dir).map_err(|_| io)?;
    let file = dir.join(name);
    std::fs::write(&file, &data).map_err(|_| io)?;
    let mut s = state.lock().unwrap();
    if s.job.busy() || s.auth.paired() {
        return Err(BUSY);
    }
    s.lan = None;
    s.revoke();
    std::process::Command::new(&file)
        .current_dir(&dir)
        .spawn()
        .map_err(|_| io)?;
    crate::shell::emit("quit");
    Ok(json!({"installing":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Queries the public latest release without downloading an installer"]
    async fn github_check() {
        let state = std::sync::Arc::new(std::sync::Mutex::new(crate::Server::new(8765)));
        let status = run(state, None).await.unwrap();
        assert!(status["available"].is_boolean());
    }
    #[test]
    fn versions_and_source() {
        assert!(version("3.10.0") > version("3.2.1"));
        for bad in ["03.0.0", "3.1.0-beta", "3.1", "../v3.0.0"] {
            assert!(version(bad).is_none())
        }
        let r:Release=serde_json::from_value(json!({"tag_name":"v3.1.0","prerelease":false,"draft":false,
            "assets":[{"name":"foo","size":12,"digest":format!("sha256:{}","0".repeat(64)),"browser_download_url":"https://example.org/foo"}]})).unwrap();
        assert!(r.asset("foo", 32).is_err());
        assert!(verify("test", b"test", &[0; 64]).is_err());
    }
    #[test]
    #[ignore = "Checks a locally built signed installer"]
    fn packaged_signature() {
        let name = format!(
            "KeyFlow-{}-Windows-x64-Setup.exe",
            env!("CARGO_PKG_VERSION")
        );
        let data = std::fs::read(format!("dist/{name}")).unwrap();
        let sig = std::fs::read(format!("dist/{name}.sig")).unwrap();
        verify(&name, &data, &sig).unwrap();
        assert!(verify("different.exe", &data, &sig).is_err());
    }
}
