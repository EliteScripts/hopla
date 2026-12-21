//! Premium catalog (HCS-080): a full catalog snapshot, signed with Ed25519 by the maintainer.
//! `hopla` reads it in place of the built-in catalog only if the signature matches the public key
//! compiled into this binary. Nothing is downloaded here: the subscriber gets the file and installs it.
use anyhow::{Context, Result, bail, ensure};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "hopla-catalog-bundle/1";

/// Maintainer public key (64 hex), set at release build time (`HOPLA_PREMIUM_PUBKEY`).
const PUBKEY: Option<&str> = option_env!("HOPLA_PREMIUM_PUBKEY");

#[derive(Debug, Serialize, Deserialize)]
pub struct Payload {
    pub format: String,
    pub created: String,
    /// Relative path -> text content (TOML or JSON).
    pub files: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
struct Bundle {
    /// The exact signed bytes: a JSON `Payload`.
    payload: String,
    /// Ed25519 signature of `payload`, hex.
    signature: String,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex<const N: usize>(s: &str) -> Result<[u8; N]> {
    let s = s.trim();
    ensure!(
        s.len() == 2 * N && s.bytes().all(|c| c.is_ascii_hexdigit()),
        "expected {} hex characters",
        2 * N
    );
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16)?;
    }
    Ok(out)
}

/// HCS-080: only catalog data files, under known folders, never outside the extraction dir.
fn allowed(path: &str) -> bool {
    let ok_seg = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._@-".contains(&c))
    };
    let top_ok = matches!(
        path.split('/').next(),
        Some("recipes" | "evidence" | "benchmarks")
    ) || path == "official-sources.toml";
    top_ok && path.split('/').all(ok_seg) && (path.ends_with(".toml") || path.ends_with(".json"))
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect(root, &p, out)?;
            continue;
        }
        let rel = p.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
        if allowed(&rel) {
            out.insert(
                rel,
                fs::read_to_string(&p).with_context(|| p.display().to_string())?,
            );
        }
    }
    Ok(())
}

/// Writes a new secret key file (mode 0600, never overwritten); returns the public key hex.
pub fn keygen(out: &Path) -> Result<String> {
    let mut seed = [0u8; 32];
    fs::File::open("/dev/urandom")?.read_exact(&mut seed)?;
    let key = SigningKey::from_bytes(&seed);
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(out).with_context(|| {
        format!(
            "create {} (an existing key is never overwritten)",
            out.display()
        )
    })?;
    f.write_all(hex(&seed).as_bytes())?;
    Ok(hex(&key.verifying_key().to_bytes()))
}

/// Signs the whole catalog at `root` into one bundle file. Returns the number of files.
pub fn pack(root: &Path, secret: &Path, created: &str, out: &Path) -> Result<usize> {
    let key = SigningKey::from_bytes(&unhex::<32>(&fs::read_to_string(secret)?)?);
    let mut files = BTreeMap::new();
    for sub in ["recipes", "evidence", "benchmarks"] {
        collect(root, &root.join(sub), &mut files)?;
    }
    collect_one(root, "official-sources.toml", &mut files)?;
    ensure!(
        files.keys().any(|k| k.starts_with("recipes/")),
        "no recipes under {}",
        root.display()
    );
    let n = files.len();
    let payload = serde_json::to_string(&Payload {
        format: FORMAT.into(),
        created: created.into(),
        files,
    })?;
    let signature = hex(&key.sign(payload.as_bytes()).to_bytes());
    fs::write(
        out,
        serde_json::to_string(&Bundle { payload, signature })? + "\n",
    )?;
    Ok(n)
}

fn collect_one(root: &Path, rel: &str, out: &mut BTreeMap<String, String>) -> Result<()> {
    let p = root.join(rel);
    out.insert(
        rel.into(),
        fs::read_to_string(&p).with_context(|| p.display().to_string())?,
    );
    Ok(())
}

/// HCS-080: signature first, then format and paths. Any failure rejects the whole bundle.
pub fn verify(bytes: &[u8], pubkey: &[u8; 32]) -> Result<Payload> {
    let b: Bundle = serde_json::from_slice(bytes).context("not a HOPLA catalog bundle")?;
    let key = VerifyingKey::from_bytes(pubkey).context("bad public key")?;
    let sig = Signature::from_bytes(&unhex::<64>(&b.signature)?);
    key.verify_strict(b.payload.as_bytes(), &sig).map_err(|_| {
        anyhow::anyhow!("signature does not match: bundle altered or not from the maintainer")
    })?;
    let p: Payload = serde_json::from_str(&b.payload)?;
    ensure!(p.format == FORMAT, "unsupported bundle format {}", p.format);
    if let Some(bad) = p.files.keys().find(|k| !allowed(k)) {
        bail!("bundle path refused: {bad}");
    }
    ensure!(
        p.files.contains_key("official-sources.toml"),
        "bundle has no official-sources.toml"
    );
    Ok(p)
}

fn build_key() -> Result<[u8; 32]> {
    let k = PUBKEY.filter(|k| !k.is_empty()).context(
        "this build has no premium key: premium catalogs are read by release builds only",
    )?;
    unhex::<32>(k)
}

fn installed() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_DATA_HOME").filter(|x| !x.is_empty()) {
        Some(x) => PathBuf::from(x),
        None => {
            PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).join(".local/share")
        }
    };
    Ok(base.join("hopla").join("premium-catalog.json"))
}

/// Checks a bundle against this binary's key, then keeps a copy. Returns (files, created).
pub fn install(file: &Path) -> Result<(usize, String)> {
    let bytes = fs::read(file).with_context(|| file.display().to_string())?;
    let p = verify(&bytes, &build_key()?)?;
    let dst = installed()?;
    fs::create_dir_all(dst.parent().unwrap())?;
    let tmp = dst.with_extension("json.tmp");
    fs::write(&tmp, &bytes)?;
    fs::rename(&tmp, &dst)?;
    Ok((p.files.len(), p.created))
}

pub fn remove() -> Result<bool> {
    let p = installed()?;
    if p.is_file() {
        fs::remove_file(p)?;
        return Ok(true);
    }
    Ok(false)
}

/// The installed premium catalog, extracted, with its date; `None` when none is installed.
/// A bundle that no longer verifies is an error, so the caller can say so and fall back.
pub fn dir() -> Result<Option<(PathBuf, String)>> {
    let p = installed()?;
    if !p.is_file() {
        return Ok(None);
    }
    let payload = verify(&fs::read(&p)?, &build_key()?)
        .with_context(|| format!("premium catalog {}", p.display()))?;
    let d = crate::embedded::extract(
        payload
            .files
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_bytes())),
    )?;
    Ok(Some((d, payload.created)))
}

pub fn status() -> Result<String> {
    let p = installed()?;
    Ok(match (PUBKEY.filter(|k| !k.is_empty()), p.is_file()) {
        (None, _) => "this build reads the free built-in catalog only (no premium key)".into(),
        (Some(_), false) => "no premium catalog installed: free built-in catalog".into(),
        (Some(_), true) => match dir() {
            Ok(Some((_, created))) => format!(
                "premium catalog of {created}, signature ok ({})",
                p.display()
            ),
            Ok(None) => unreachable!(),
            Err(e) => format!("premium catalog refused: {e:#}. Using the free built-in catalog."),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hopla-premium-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn repo_catalog() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog")
    }

    fn signed(d: &Path) -> (Vec<u8>, [u8; 32]) {
        let pk = keygen(&d.join("k")).unwrap();
        pack(
            &repo_catalog(),
            &d.join("k"),
            "2026-12-21",
            &d.join("b.json"),
        )
        .unwrap();
        (
            fs::read(d.join("b.json")).unwrap(),
            unhex::<32>(&pk).unwrap(),
        )
    }

    #[test]
    fn signed_bundle_verifies_and_keeps_every_recipe_hcs080() {
        let d = tmp("ok");
        let (b, pk) = signed(&d);
        let p = verify(&b, &pk).unwrap();
        let n = fs::read_dir(repo_catalog().join("recipes"))
            .unwrap()
            .count();
        assert_eq!(
            p.files.keys().filter(|k| k.starts_with("recipes/")).count(),
            n
        );
        assert!(!p.files.contains_key("premium.toml"));
        // The secret key file is private and never overwritten.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(d.join("k")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(keygen(&d.join("k")).is_err());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn altered_or_foreign_bundle_is_refused_hcs080() {
        let d = tmp("bad");
        let (b, pk) = signed(&d);
        let mut v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        let altered = v["payload"]
            .as_str()
            .unwrap()
            .replacen("verify", "verifx", 1);
        v["payload"] = altered.into();
        assert!(verify(&serde_json::to_vec(&v).unwrap(), &pk).is_err());
        let other = keygen(&d.join("k2")).unwrap();
        assert!(verify(&b, &unhex::<32>(&other).unwrap()).is_err());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn signed_bundle_with_escaping_path_is_refused_hcs080() {
        let d = tmp("path");
        keygen(&d.join("k")).unwrap();
        let seed = unhex::<32>(&fs::read_to_string(d.join("k")).unwrap()).unwrap();
        let key = SigningKey::from_bytes(&seed);
        for bad in [
            "../x.toml",
            "recipes/../../x.toml",
            "/etc/x.toml",
            "recipes/a.sh",
            "src/a.toml",
        ] {
            let mut files = BTreeMap::new();
            files.insert("official-sources.toml".into(), String::new());
            files.insert(bad.to_string(), String::new());
            let payload = serde_json::to_string(&Payload {
                format: FORMAT.into(),
                created: "x".into(),
                files,
            })
            .unwrap();
            let signature = hex(&key.sign(payload.as_bytes()).to_bytes());
            let b = serde_json::to_vec(&Bundle { payload, signature }).unwrap();
            let e = verify(&b, &key.verifying_key().to_bytes()).unwrap_err();
            assert!(e.to_string().contains("refused"), "{bad}: {e}");
        }
        fs::remove_dir_all(d).unwrap();
    }
}
