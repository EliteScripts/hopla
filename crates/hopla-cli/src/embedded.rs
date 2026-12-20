//! The catalog compiled into the binary (build.rs), extracted once to a content-addressed cache
//! directory: a given binary always reads exactly the catalog it was built with.
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

include!(concat!(env!("OUT_DIR"), "/catalog_files.rs"));

fn cache_root() -> Result<PathBuf> {
    if let Some(x) = std::env::var_os("XDG_CACHE_HOME").filter(|x| !x.is_empty()) {
        return Ok(PathBuf::from(x));
    }
    let home = std::env::var_os("HOME").context("neither XDG_CACHE_HOME nor HOME is set")?;
    Ok(PathBuf::from(home).join(".cache"))
}

pub fn dir() -> Result<PathBuf> {
    let mut h = Sha256::new();
    for (p, b) in FILES {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p.as_bytes());
        h.update((b.len() as u64).to_le_bytes());
        h.update(b);
    }
    let id: String = h
        .finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    let base = cache_root()?.join("hopla").join("catalog");
    let dst = base.join(&id);
    if dst.join(".complete").is_file() {
        return Ok(dst);
    }
    // Write to a private temp dir, then rename: readers never see a half-written catalog.
    fs::create_dir_all(&base)?;
    let tmp = base.join(format!(".tmp-{id}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    for (p, b) in FILES {
        let f = tmp.join(p);
        fs::create_dir_all(f.parent().unwrap())?;
        fs::write(&f, b)?;
    }
    fs::write(tmp.join(".complete"), id.as_bytes())?;
    match fs::rename(&tmp, &dst) {
        Ok(()) => Ok(dst),
        Err(_) if dst.join(".complete").is_file() => {
            let _ = fs::remove_dir_all(&tmp); // another process won the race
            Ok(dst)
        }
        Err(e) => Err(e).with_context(|| format!("install catalog in {}", dst.display())),
    }
}
