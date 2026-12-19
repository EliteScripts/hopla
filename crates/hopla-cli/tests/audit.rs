//! Tests de bout en bout du binaire sur un projet témoin.

use std::process::Command;

fn hopla(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hopla"))
        .args(args)
        .env_remove("RUSTC_WRAPPER")
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
    )
}

#[test]
fn audit_projet_temoin() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sample-project");
    let (ok, out) = hopla(&["audit", dir, "--json"]);
    assert!(ok, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let ids: Vec<&str> = v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    for expected in [
        "cargo-lock-missing",
        "no-compiler-cache",
        "dev-debuginfo-default",
        "docker-no-dep-cache",
        "ci-no-cache",
        "ci-incremental",
        "ci-tests-runner",
    ] {
        assert!(ids.contains(&expected), "{expected} absent de {ids:?}");
    }
    // Le workflow déclenché par tag est une release : aucun conseil de cache.
    let release: Vec<&serde_json::Value> = v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["title"].as_str().unwrap().contains("tag-build.yml"))
        .collect();
    assert_eq!(release.len(), 1, "{release:?}");
    assert_eq!(release[0]["id"], "ci-release-no-cache-ok");
}

#[test]
fn audit_refuse_dossier_sans_cargo() {
    let (ok, out) = hopla(&["audit", env!("CARGO_MANIFEST_DIR"), "--json"]);
    // Le crate lui-même a un Cargo.toml : on vise un dossier qui n'en a pas.
    assert!(ok, "{out}");
    let (ok, out) = hopla(&["audit", concat!(env!("CARGO_MANIFEST_DIR"), "/src")]);
    assert!(!ok && out.contains("pas de Cargo.toml"), "{out}");
}

#[test]
fn catalogue_du_depot_valide_et_indexe() {
    let cat = concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog");
    let (ok, out) = hopla(&["catalog", "--dir", cat, "validate"]);
    assert!(ok, "{out}");
    let (ok, out) = hopla(&["catalog", "--dir", cat, "index", "--check"]);
    assert!(ok, "{out}");
}
