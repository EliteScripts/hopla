//! Helpers shared by the integration tests.
#![allow(dead_code)]

use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

pub fn copy(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy(&p, &dst.join(e.file_name()));
        } else {
            fs::copy(&p, dst.join(e.file_name())).unwrap();
        }
    }
}

fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

fn json_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            json_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
}

/// Makes a catalog copy offer every recipe on every system (HCS-006), moves every evidence
/// hash along (recipe hash in all evidence, review hash in appeals) and copies the Linux
/// roundtrip and benches as the other systems', so its statuses do not change. The engine is then tested the same way on Linux, macOS and Windows. The catalog's
/// own claim stays what its evidence proves; this copy only lives in the temp dir.
pub fn offer_everywhere(cat: &Path) {
    for e in fs::read_dir(cat.join("recipes")).unwrap().flatten() {
        let p = e.path();
        let old = fs::read_to_string(&p).unwrap();
        let start = old.find("os = [").expect("applies.os");
        let end = start + old[start..].find(']').unwrap() + 1;
        let mut new = old.clone();
        new.replace_range(start..end, r#"os = ["linux", "macos", "windows"]"#);
        if new == old {
            continue;
        }
        fs::write(&p, &new).unwrap();
        let mut moved = vec![(sha(old.as_bytes()), sha(new.as_bytes()))];
        let ev = cat.join("evidence").join(p.file_stem().unwrap());
        let mut reviews = Vec::new();
        json_files(&ev.join("reviews"), &mut reviews);
        for r in &reviews {
            let b = fs::read_to_string(r).unwrap();
            let nb = b.replace(&moved[0].0, &moved[0].1);
            moved.push((sha(b.as_bytes()), sha(nb.as_bytes())));
            fs::write(r, nb).unwrap();
        }
        let mut rest = Vec::new();
        json_files(&ev, &mut rest);
        for f in rest.iter().filter(|f| !reviews.contains(f)) {
            let mut b = fs::read_to_string(f).unwrap();
            for (o, n) in &moved {
                b = b.replace(o.as_str(), n);
            }
            fs::write(f, b).unwrap();
        }
        // Linux evidence stands in for the other systems' (HCS-006): roundtrip and local benches.
        for (os, name) in [("macos", "Darwin"), ("windows", "Windows")] {
            let rt = ev.join("roundtrip.json");
            if rt.exists() {
                fs::copy(&rt, ev.join(format!("roundtrip-{os}.json"))).unwrap();
            }
            let mut benches = Vec::new();
            json_files(&ev.join("bench"), &mut benches);
            for f in benches
                .iter()
                .filter(|f| !f.to_string_lossy().contains("-on-"))
            {
                let b = fs::read_to_string(f).unwrap();
                let stem = f.file_stem().unwrap().to_string_lossy();
                let to = f.with_file_name(format!("{stem}-on-{os}.json"));
                fs::write(
                    to,
                    b.replace("\"os\": \"Linux", &format!("\"os\": \"{name}")),
                )
                .unwrap();
            }
        }
    }
}

/// The catalog the tests read: the repository's on Linux, where its evidence was produced;
/// elsewhere a copy offered on every system, made once per test binary.
pub fn catalog() -> PathBuf {
    if cfg!(target_os = "linux") {
        return repo().join("catalog");
    }
    static CAT: OnceLock<PathBuf> = OnceLock::new();
    CAT.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("hopla-catalog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        copy(&repo().join("catalog"), &d);
        offer_everywhere(&d);
        d
    })
    .clone()
}
