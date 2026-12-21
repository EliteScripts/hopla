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

fn copy_dir(src: &std::path::Path, dst: &std::path::Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &dst.join(e.file_name()));
        } else {
            std::fs::copy(&p, dst.join(e.file_name())).unwrap();
        }
    }
}

#[test]
fn community_reviews_count_as_one_vendor_and_any_can_block_hcs050() {
    let dst = std::env::temp_dir().join(format!("hopla-community-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dst);
    copy_dir(std::path::Path::new(CATALOG), &dst);
    let id = "rust-ci-sccache";
    let reviews = dst.join("evidence").join(id).join("reviews");
    let old: serde_json::Value =
        serde_json::from_slice(&std::fs::read(reviews.join("groq.json")).unwrap()).unwrap();
    let sha = old["recipe_sha256"].as_str().unwrap().to_string();
    std::fs::remove_dir_all(&reviews).unwrap();
    std::fs::create_dir_all(&reviews).unwrap();
    let write = |name: &str, vendor: &str, verdict: &str| {
        let doc = serde_json::json!({
            "recipe_sha256": sha, "reviewer": format!("human:{name}"), "vendor": vendor,
            "verdict": verdict, "date": "2026-12-21", "findings": ["checked"],
            "source": "https://github.com/EliteScripts/hopla/issues/1",
        });
        std::fs::write(reviews.join(format!("{name}.json")), doc.to_string()).unwrap();
    };
    let dir = dst.to_str().unwrap().to_string();
    let status = || {
        let (ok, out) = hopla(&["catalog", "--dir", &dir, "status", "--json"]);
        assert!(ok, "{out}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        v.as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .unwrap()["status"]
            .as_str()
            .unwrap()
            .to_string()
    };
    write("community-a", "community", "pass");
    write("community-b", "community", "pass");
    assert_eq!(status(), "tested", "two community reviews are one vendor");
    write("human", "human", "pass");
    assert_eq!(status(), "verified");
    write("community-c", "community", "block");
    assert_eq!(status(), "tested", "one community block stops it");
    std::fs::remove_dir_all(&dst).unwrap();
}
