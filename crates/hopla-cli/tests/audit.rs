//! End-to-end tests of the binary.

use std::process::Command;

mod common;
use common::{catalog, copy, offer_everywhere};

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
    ] {
        assert!(ids.contains(&expected), "{expected} missing from {ids:?}");
    }
    // cargo-nextest: measured slower and broke tests (studies/rust-ci-nextest_*): never suggested.
    assert!(!ids.contains(&"ci-tests-runner"), "{ids:?}");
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
fn community_reviews_count_as_one_vendor_and_any_can_block_hcs050() {
    let dst = std::env::temp_dir().join(format!("hopla-community-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dst);
    copy(std::path::Path::new(CATALOG), &dst);
    offer_everywhere(&dst);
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

#[test]
fn projects_lists_each_cargo_project_and_audit_puts_verified_recipes_first() {
    let cat = catalog();
    let cat = cat.to_str().unwrap();
    let fx = std::path::Path::new(CATALOG).join("fixtures");
    let dst = std::env::temp_dir().join(format!("hopla-projects-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dst);
    copy(&fx.join("bin-minimal"), &dst.join("one"));
    copy(&fx.join("bin-optimized"), &dst.join("group/two"));
    copy(&fx.join("bin-minimal"), &dst.join("target/skipped"));
    let d = dst.to_str().unwrap();

    let (ok, out) = hopla(&["projects", d, "--catalog", cat]);
    assert!(ok, "{out}");
    assert!(
        out.contains("Cargo projects in") && out.contains("(2)"),
        "{out}"
    );
    let rows: Vec<&str> = out
        .lines()
        .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    assert_eq!(rows.len(), 2, "{out}");
    assert!(
        rows[0].contains(&format!("group{}two", std::path::MAIN_SEPARATOR))
            && rows[1].ends_with("one"),
        "{rows:?}"
    );
    assert!(rows[1].contains(" to do"), "{rows:?}");
    // Piped: no colour codes.
    assert!(!out.contains('\x1b'), "{out}");

    let one = dst.join("one");
    let (ok, out) = hopla(&[
        "audit",
        one.to_str().unwrap(),
        "--no-target-size",
        "--catalog",
        cat,
    ]);
    assert!(ok, "{out}");
    let todo: Vec<&str> = out
        .lines()
        .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    assert!(!todo.is_empty() && out.contains("To do ("), "{out}");
    let first_tested = todo
        .iter()
        .position(|l| l.contains(" tested "))
        .unwrap_or(todo.len());
    assert!(
        todo[first_tested..]
            .iter()
            .all(|l| !l.contains(" verified ")),
        "verified first: {todo:?}"
    );
    std::fs::remove_dir_all(&dst).unwrap();
}

#[test]
fn a_recipe_a_review_blocks_is_shown_blocked_never_as_a_todo_hcs052() {
    use sha2::{Digest, Sha256};
    let id = "rust-dev-debuginfo-reduce";
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../catalog/fixtures/bin-minimal"
    );
    let live = catalog();
    let (ok, out) = hopla(&[
        "audit",
        fixture,
        "--no-target-size",
        "--catalog",
        live.to_str().unwrap(),
    ]);
    assert!(ok && out.contains(&format!(". {id} ")), "{out}");

    let cat = std::env::temp_dir().join(format!("hopla-blocked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cat);
    copy(std::path::Path::new(CATALOG), &cat);
    offer_everywhere(&cat);
    // One named by an audit finding, one found by its detect alone.
    let ids = [id, "rust-dev-split-debuginfo"];
    for id in ids {
        let sha = format!(
            "{:x}",
            Sha256::digest(std::fs::read(cat.join(format!("recipes/{id}.toml"))).unwrap())
        );
        let review = format!(
            r#"{{"recipe_sha256": "{sha}", "reviewer": "human:test", "vendor": "human", "verdict": "block", "date": "2026-12-01", "findings": ["x"]}}"#
        );
        std::fs::write(
            cat.join(format!("evidence/{id}/reviews/human-test.json")),
            review,
        )
        .unwrap();
    }
    let (ok, out) = hopla(&[
        "audit",
        fixture,
        "--no-target-size",
        "--catalog",
        cat.to_str().unwrap(),
    ]);
    assert!(ok, "{out}");
    for id in ids {
        assert!(
            !out.contains(&format!(". {id} ")),
            "listed as a todo: {out}"
        );
        assert!(
            out.contains(&format!("recipe {id}: blocked by a review")),
            "{out}"
        );
    }
    std::fs::remove_dir_all(&cat).unwrap();
}

/// HCS-006: each system a recipe lists needs its own roundtrip, and a local build's gain its own
/// bench; a workflow change speeds up a build on the CI runner, whatever system runs HOPLA.
#[test]
fn each_listed_system_needs_its_own_roundtrip_and_local_bench_hcs006() {
    let cat = std::env::temp_dir().join(format!("hopla-hcs006-ev-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cat);
    copy(&common::repo().join("catalog"), &cat);
    offer_everywhere(&cat);
    let ids = ["rust-ci-debuginfo-off", "rust-dev-debuginfo-reduce"];
    for id in ids {
        let ev = cat.join("evidence").join(id);
        // Without reviews the best status is tested (HCS-050), whatever the live reviews say.
        std::fs::remove_dir_all(ev.join("reviews")).unwrap();
        // Every listed system has its roundtrip, as offer_everywhere gives it, except macOS.
        std::fs::copy(ev.join("roundtrip.json"), ev.join("roundtrip-windows.json")).unwrap();
        let _ = std::fs::remove_file(ev.join("roundtrip-macos.json"));
        for f in std::fs::read_dir(ev.join("bench")).unwrap().flatten() {
            if f.file_name().to_string_lossy().ends_with("-on-macos.json") {
                std::fs::remove_file(f.path()).unwrap();
            }
        }
    }
    let status = |id: &str| {
        let (ok, out) = hopla(&["catalog", "--dir", cat.to_str().unwrap(), "status"]);
        assert!(ok, "{out}");
        let mut lines = out.lines().skip_while(|l| !l.starts_with(id));
        let first = lines.next().unwrap_or_default().to_string();
        let rest: Vec<String> = lines
            .take_while(|l| l.starts_with(' '))
            .map(String::from)
            .collect();
        first + &rest.concat()
    };
    for id in ids {
        let s = status(id);
        assert!(
            s.contains(" sourced ") && s.contains("HCS-006: no roundtrip evidence on macos"),
            "{s}"
        );
        let ev = cat.join("evidence").join(id);
        std::fs::copy(ev.join("roundtrip.json"), ev.join("roundtrip-macos.json")).unwrap();
    }
    let ci = status(ids[0]);
    assert!(ci.contains(" tested ") && !ci.contains("HCS-006"), "{ci}");
    let dev = status(ids[1]);
    assert!(
        dev.contains(" tested ") && dev.contains("HCS-006: no passing local bench on macos"),
        "{dev}"
    );
    let _ = std::fs::remove_dir_all(&cat);
}

/// HCS-006: `check-apply` fails for a recipe that lists the system it runs on, and only records
/// what it found for one that does not.
#[test]
fn check_apply_fails_only_for_recipes_listing_this_system_hcs006() {
    let cat = std::env::temp_dir().join(format!("hopla-hcs006-ca-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cat);
    copy(&common::repo().join("catalog"), &cat);
    let host = std::env::consts::OS;
    let other = ["linux", "macos", "windows"]
        .into_iter()
        .find(|o| *o != host)
        .unwrap();
    let p = cat.join("recipes/rust-dev-debuginfo-reduce.toml");
    let r = std::fs::read_to_string(&p).unwrap();
    let start = r.find("os = [").unwrap();
    let end = start + r[start..].find(']').unwrap() + 1;
    let run = |os: &str| {
        let mut x = r.replace(
            r#"run = ["cargo build --offline", "cargo test --offline"]"#,
            r#"run = ["cargo build --offline --no-such-flag"]"#,
        );
        x.replace_range(start..end, &format!(r#"os = ["{os}"]"#));
        std::fs::write(&p, x).unwrap();
        let d = cat.to_str().unwrap();
        hopla(&[
            "catalog",
            "--dir",
            d,
            "check-apply",
            "rust-dev-debuginfo-reduce",
            "--build",
        ])
    };
    let (ok, out) = run(host);
    assert!(!ok && out.contains("verify=Fail"), "{out}");
    let (ok, out) = run(other);
    assert!(ok && out.contains("verify=Fail"), "{out}");
    let _ = std::fs::remove_dir_all(&cat);
}
