//! End-to-end tests of the binary.

use std::process::Command;

fn hopla(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hopla"))
        .args(args)
        .env_remove("RUSTC_WRAPPER")
        .env_remove("HOPLA_CATALOG")
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
    )
}

const CATALOG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog");

#[test]
fn audit_sample_project() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sample-project");
    let (ok, out) = hopla(&["audit", dir, "--json"]);
    assert!(ok, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let findings = v["findings"].as_array().unwrap();
    let ids: Vec<&str> = findings.iter().map(|f| f["id"].as_str().unwrap()).collect();
    for expected in [
        "cargo-lock-missing",
        "no-compiler-cache",
        "dev-debuginfo-default",
        "docker-no-dep-cache",
        "ci-no-cache",
        "ci-incremental",
        "ci-tests-runner",
    ] {
        assert!(ids.contains(&expected), "{expected} missing from {ids:?}");
    }
    // A tag-triggered workflow is a release: never a cache suggestion.
    let release: Vec<_> = findings
        .iter()
        .filter(|f| f["title"].as_str().unwrap().contains("tag-build.yml"))
        .collect();
    assert_eq!(release.len(), 1, "{release:?}");
    assert_eq!(release[0]["id"], "ci-release-no-cache-ok");
}

#[test]
fn audit_rejects_non_cargo_dir() {
    let (ok, out) = hopla(&["audit", concat!(env!("CARGO_MANIFEST_DIR"), "/src")]);
    assert!(!ok && out.contains("no Cargo.toml"), "{out}");
}

#[test]
fn repo_catalog_is_valid_indexed_and_never_overclaims() {
    let (ok, out) = hopla(&["catalog", "--dir", CATALOG, "validate"]);
    assert!(ok, "{out}");
    let (ok, out) = hopla(&["catalog", "--dir", CATALOG, "index", "--check"]);
    assert!(ok, "{out}");
    let (ok, out) = hopla(&["catalog", "--dir", CATALOG, "status", "--json"]);
    assert!(ok, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    for r in v.as_array().unwrap() {
        // Without benchmark and review evidence nothing may be verified.
        let ev = std::path::Path::new(CATALOG)
            .join("evidence")
            .join(r["id"].as_str().unwrap());
        if !ev.join("reviews").is_dir() {
            assert_ne!(r["status"], "verified", "{r}");
        }
    }
}

#[test]
fn free_binary_leaves_out_premium_recipes_hcs080() {
    // Outside the repo, `hopla` reads its built-in catalog: no premium id may appear there.
    let premium = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/premium.toml"),
    )
    .unwrap();
    let ids: Vec<&str> = premium
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split('=').next().unwrap().trim().trim_matches('"'))
        .collect();
    assert!(!ids.is_empty());
    let cache = std::env::temp_dir().join(format!("hopla-free-{}", std::process::id()));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_hopla"))
        .args(["catalog", "status"])
        .current_dir(std::env::temp_dir())
        .env_remove("HOPLA_CATALOG")
        .env("XDG_CACHE_HOME", &cache)
        .env("XDG_DATA_HOME", &cache)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("rust-sccache-local"),
        "{text}"
    );
    for id in ids {
        assert!(
            !text.contains(id),
            "premium recipe {id} embedded in the free binary"
        );
    }
    let _ = std::fs::remove_dir_all(cache);
}
