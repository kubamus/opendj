//! Downloads the stem separation models the first time a deck needs them,
//! from the same place the desktop app gets them, checked against the
//! hashes the engine knows them by. With them, a track has instant stems
//! a moment after it loads (Spleeter), and high-quality stems
//! (HTDemucs, on the GPU) when asked for.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Where the models are published (the desktop's `MODELS_URL`).
const MODELS_URL: &str = "https://github.com/openwave-studio/opendj/releases/download/stem-models";

/// Lets the engine download a model when it first needs one.
pub fn install() {
    opendj_engine::separation::set_fetch(Box::new(|name, hash, to| {
        download(&format!("{MODELS_URL}/{name}"), to)?;
        check(to, hash)
    }));
}

fn download(url: &str, to: &Path) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15 * 60)))
        .user_agent(format!("openDJ-tablet/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut reader = response.body_mut().with_config().limit(1 << 30).reader();
    let mut out = std::fs::File::create(to).map_err(|e| e.to_string())?;
    std::io::copy(&mut reader, &mut out).map_err(|e| e.to_string())?;
    Ok(())
}

/// The file's SHA-256 must be `want` (hex). The stem models are all pinned
/// by SHA-256.
fn check(file: &Path, want: &str) -> Result<(), String> {
    let got = sha256(file)?;
    if got.eq_ignore_ascii_case(want) {
        Ok(())
    } else {
        Err("the download is damaged (checksum mismatch)".into())
    }
}

fn sha256(file: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_hash() {
        let file = std::env::temp_dir().join(format!("opendj-tablet-model-{}", std::process::id()));
        std::fs::write(&file, b"abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(check(&file, abc).is_ok());
        assert!(check(&file, &abc.to_uppercase()).is_ok());
        assert!(check(&file, "00").is_err());
        let _ = std::fs::remove_file(file);
    }
}
