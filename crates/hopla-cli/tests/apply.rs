//! End-to-end `hopla apply` / `hopla rollback` on a copy of a fixture project.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod common;
use common::{catalog, copy, offer_everywhere, repo};

/// The engine reads Cargo's own variables (HCS-020 `cargo_unset`): run it without the caller's,
/// so a CI that sets `CARGO_PROFILE_DEV_DEBUG` gets the same result as a bare shell.
fn bin() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_hopla"));
    for (k, _) in std::env::vars_os() {
        if let Some(k) = k.to_str()
            && (k.starts_with("CARGO_PROFILE_")
                || k.starts_with("CARGO_BUILD_")
                || k == "RUSTC_WRAPPER"
                || k == "RUSTC_WORKSPACE_WRAPPER")
        {
            c.env_remove(k);
        }
    }
    c
}

fn hopla(cwd: &Path, args: &[&str]) -> Output {
    bin()
        .args(args)
        .current_dir(cwd)
        .env("HOPLA_CATALOG", catalog())
        .output()
        .unwrap()
}

/// Catalog copy without reviews: its recipes fall back to `tested` (HCS-050) whatever the
/// repository's reviews are. Used by the status-gate tests.
fn unreviewed_catalog(name: &str) -> PathBuf {
    let dst = std::env::temp_dir().join(format!("hopla-unreviewed-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dst);
    copy(&repo().join("catalog"), &dst);
    for e in fs::read_dir(dst.join("evidence")).unwrap().flatten() {
        let _ = fs::remove_dir_all(e.path().join("reviews"));
    }
    offer_everywhere(&dst);
    dst
}

/// The same copy, made once: apply mechanics are tested on a `tested` recipe with
/// `--allow-unproven`, whatever the repository's reviews say at the time (HCS-050/052).
fn unproven() -> PathBuf {
    static CAT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    CAT.get_or_init(|| unreviewed_catalog("shared")).clone()
}

fn hopla_unproven(cwd: &Path, args: &[&str]) -> Output {
    bin()
        .args(args)
        .current_dir(cwd)
        .env("HOPLA_CATALOG", unproven())
        .output()
        .unwrap()
}

fn project(name: &str) -> PathBuf {
    let dst = std::env::temp_dir().join(format!("hopla-apply-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dst);
    copy(&repo().join("catalog/fixtures/ci-workflow"), &dst);
    dst
}

fn read_all(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((
                    p.strip_prefix(root).unwrap().to_path_buf(),
                    fs::read(&p).unwrap(),
                ));
            }
        }
    }
    out.sort();
    out
}

const ID: &str = "rust-ci-rust-cache";

#[test]
fn dry_run_writes_nothing_and_unproven_needs_consent() {
    let p = project("dry");
    let cat = unreviewed_catalog("dry");
    let hopla = |cwd: &Path, args: &[&str]| {
        bin()
            .args(args)
            .current_dir(cwd)
            .env("HOPLA_CATALOG", &cat)
            .output()
            .unwrap()
    };
    let before = read_all(&p);
    let o = hopla(&p, &["apply", ID, "--allow-unproven"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("+      - uses: Swatinem/rust-cache@"));
    assert_eq!(read_all(&p), before, "dry run must not write");
    let o = hopla(&p, &["apply", ID, "--yes"]);
    assert!(
        !o.status.success(),
        "a non-verified recipe needs --allow-unproven"
    );
    assert_eq!(read_all(&p), before);
    fs::remove_dir_all(&p).unwrap();
    fs::remove_dir_all(&cat).unwrap();
}

#[test]
fn the_cost_of_a_change_is_shown_before_it_is_written_hcs008() {
    let p = project("cost");
    // Offered here whatever the state of the repository's per-system evidence (HCS-006).
    let cat = unreviewed_catalog("cost");
    let ev = cat.join("evidence/rust-ci-debuginfo-line-tables");
    for os in ["macos", "windows"] {
        fs::copy(
            ev.join("roundtrip.json"),
            ev.join(format!("roundtrip-{os}.json")),
        )
        .unwrap();
    }
    let hopla_unproven = |cwd: &Path, args: &[&str]| {
        bin()
            .args(args)
            .current_dir(cwd)
            .env("HOPLA_CATALOG", &cat)
            .output()
            .unwrap()
    };
    let before = read_all(&p);
    let cost = "cost: debuggers show no variables or function parameters";
    let o = hopla_unproven(&p, &["apply", "rust-ci-debuginfo-line-tables"]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success() && out.contains(cost),
        "{out}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(read_all(&p), before, "dry run must not write");
    // The audit's to-do list names it too, next to the recipe.
    let o = hopla_unproven(&p, &["audit", p.to_str().unwrap(), "--no-target-size"]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains(cost), "{out}");
    fs::remove_dir_all(&p).unwrap();
    fs::remove_dir_all(&cat).unwrap();
}

#[test]
fn apply_then_rollback_is_byte_identical_and_guards_later_edits() {
    let p = project("roundtrip");
    let before = read_all(&p);
    // --no-verify: this test is about bytes; the build check would add target/ and Cargo.lock.
    let o = hopla_unproven(
        &p,
        &["apply", ID, "--yes", "--no-verify", "--allow-unproven"],
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        fs::read_to_string(p.join(".hopla/.gitignore")).unwrap(),
        "*\n",
        "backups ignore themselves in git"
    );
    let ci = fs::read_to_string(p.join(".github/workflows/ci.yml")).unwrap();
    assert_eq!(
        ci.matches("Swatinem/rust-cache@").count(),
        2,
        "test + lint jobs"
    );
    assert_eq!(
        fs::read(p.join(".github/workflows/release.yml")).unwrap(),
        fs::read(repo().join("catalog/fixtures/ci-workflow/.github/workflows/release.yml"))
            .unwrap()
    );
    // A second apply is refused while the first is not rolled back.
    assert!(
        !hopla_unproven(
            &p,
            &["apply", ID, "--yes", "--no-verify", "--allow-unproven"]
        )
        .status
        .success()
    );
    // Edits after apply are protected.
    fs::write(
        p.join(".github/workflows/ci.yml"),
        ci.clone() + "# my edit\n",
    )
    .unwrap();
    assert!(!hopla_unproven(&p, &["rollback", ID]).status.success());
    fs::write(p.join(".github/workflows/ci.yml"), &ci).unwrap();
    let o = hopla_unproven(&p, &["rollback", ID]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        read_all(&p),
        before,
        "rollback restores every byte and removes .hopla/"
    );
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn yes_checks_the_build_and_undoes_a_change_that_breaks_it_hcs032() {
    let p = project("verify");
    // A project that does not build: the change must not stay.
    fs::write(
        p.join("src/main.rs"),
        "fn main() { compile_error!(\"broken on purpose\"); }\n",
    )
    .unwrap();
    let ci = fs::read(p.join(".github/workflows/ci.yml")).unwrap();
    let target = std::env::temp_dir().join(format!("hopla-verify-target-{}", std::process::id()));
    let o = bin()
        .args(["apply", ID, "--yes", "--allow-unproven"])
        .current_dir(&p)
        .env("HOPLA_CATALOG", unproven())
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(!o.status.success(), "a failed check fails the apply");
    // It fails without the recipe too: the recipe is not blamed.
    assert!(
        String::from_utf8_lossy(&o.stdout).contains("also fails without the recipe"),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    assert_eq!(fs::read(p.join(".github/workflows/ci.yml")).unwrap(), ci);
    assert!(!p.join(".hopla").exists(), "backup removed by the rollback");
    assert!(
        !p.join("Cargo.lock").exists(),
        "the check's Cargo.lock is removed"
    );
    fs::remove_dir_all(&p).unwrap();
    let _ = fs::remove_dir_all(&target);
}

#[test]
fn yes_keeps_no_cargo_lock_its_check_created_and_keeps_an_existing_one_hcs032() {
    let target = std::env::temp_dir().join(format!("hopla-lock-target-{}", std::process::id()));
    let apply = |p: &Path| {
        bin()
            .args(["apply", ID, "--yes", "--allow-unproven"])
            .current_dir(p)
            .env("HOPLA_CATALOG", unproven())
            .env("CARGO_TARGET_DIR", &target)
            .output()
            .unwrap()
    };
    // No lock file before: the check's build writes one, and it must not stay.
    let p = project("lock-new");
    assert!(!p.join("Cargo.lock").exists());
    let o = apply(&p);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(
        !p.join("Cargo.lock").exists(),
        "the check's Cargo.lock is removed"
    );
    fs::remove_dir_all(&p).unwrap();
    // A lock file the project already had is the user's: kept byte for byte.
    let p = project("lock-kept");
    let lock = "# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n\n[[package]]\nname = \"ci-workflow\"\nversion = \"0.1.0\"\n";
    fs::write(p.join("Cargo.lock"), lock).unwrap();
    let o = apply(&p);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(fs::read_to_string(p.join("Cargo.lock")).unwrap(), lock);
    fs::remove_dir_all(&p).unwrap();
    let _ = fs::remove_dir_all(&target);
}

#[test]
fn refuses_recipes_below_tested() {
    // A catalog copy without the roundtrip evidence: the recipe falls to `sourced`, never applied.
    let p = project("sourced");
    let cat = std::env::temp_dir().join(format!("hopla-apply-test-cat-{}", std::process::id()));
    let _ = fs::remove_dir_all(&cat);
    copy(&repo().join("catalog"), &cat);
    offer_everywhere(&cat);
    fs::remove_file(cat.join("evidence/rust-sccache-local/roundtrip.json")).unwrap();
    let o = bin()
        .args(["apply", "rust-sccache-local", "--yes", "--allow-unproven"])
        .current_dir(&p)
        .env("HOPLA_CATALOG", &cat)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("only tested or verified"));
    assert!(!p.join(".cargo/config.toml").exists(), "nothing written");
    fs::remove_dir_all(&p).unwrap();
    fs::remove_dir_all(&cat).unwrap();
}

#[test]
fn dry_run_shows_a_tested_recipe_but_writing_needs_allow_unproven() {
    // rust-sccache-local, made `tested` by removing its reviews: the diff is shown, nothing is written without the flag.
    let p = project("tested-dry-run");
    let cat = unreviewed_catalog("tested-dry-run");
    let run = |args: &[&str]| {
        bin()
            .args(args)
            .current_dir(&p)
            .env("HOPLA_CATALOG", &cat)
            .output()
            .unwrap()
    };
    let o = run(&["apply", "rust-sccache-local"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("--yes --allow-unproven"));
    let o = run(&["apply", "rust-sccache-local", "--yes"]);
    assert!(!o.status.success());
    assert!(!p.join(".cargo/config.toml").exists(), "nothing written");
    fs::remove_dir_all(&p).unwrap();
    fs::remove_dir_all(&cat).unwrap();
}

#[test]
fn apply_from_a_workspace_member_writes_the_workspace_root_hcs029() {
    let dir = std::env::temp_dir().join(format!("hopla-ws-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("app/src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers = [\"app\"]\nresolver = \"3\"\n",
    )
    .unwrap();
    let member = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    fs::write(dir.join("app/Cargo.toml"), member).unwrap();
    fs::write(dir.join("app/src/main.rs"), "fn main() {}\n").unwrap();
    let root_before = fs::read(dir.join("Cargo.toml")).unwrap();
    let app = dir.join("app");
    let id = "rust-dev-debuginfo-reduce";

    let out = hopla(&app, &["apply", id, "--yes", "--no-verify"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(err.contains("HCS-029"), "{err}");
    // The profile lands where Cargo reads it; the member is untouched.
    let root_toml = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(root_toml.contains("[profile.dev]"), "{root_toml}");
    assert_eq!(
        fs::read_to_string(dir.join("app/Cargo.toml")).unwrap(),
        member
    );
    assert!(dir.join(".hopla").is_dir() && !app.join(".hopla").exists());

    // Rollback from the member finds the backup at the root and restores it byte for byte.
    let out = hopla(&app, &["rollback", id]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(dir.join("Cargo.toml")).unwrap(), root_before);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_check_the_recipe_breaks_is_told_apart_from_one_already_failing_hcs032() {
    let p = std::env::temp_dir().join(format!("hopla-breaks-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    copy(&repo().join("catalog/fixtures/bin-minimal"), &p);
    // Builds as it is, and not once the recipe has written its setting.
    fs::write(
        p.join("build.rs"),
        "fn main() {\n    println!(\"cargo::rerun-if-changed=Cargo.toml\");\n    \
         assert!(!std::fs::read_to_string(\"Cargo.toml\").unwrap().contains(\"line-tables-only\"));\n}\n",
    )
    .unwrap();
    let before = read_all(&p);
    let target = std::env::temp_dir().join(format!("hopla-breaks-target-{}", std::process::id()));
    let o = bin()
        .args(["apply", "rust-dev-debuginfo-reduce", "--yes"])
        .current_dir(&p)
        .env("HOPLA_CATALOG", catalog())
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(!o.status.success(), "{out}");
    assert!(out.contains("breaks it on this project"), "{out}");
    assert_eq!(read_all(&p), before, "files as they were");
    fs::remove_dir_all(&p).unwrap();
    let _ = fs::remove_dir_all(&target);
}

// PATH is rebuilt with a symbolic link to `diff`: Unix only.
#[cfg(unix)]
#[test]
fn a_recipe_whose_tool_is_missing_is_refused_before_writing_hcs031() {
    // rustc-wrapper = "sccache" without sccache would break every build: never written.
    let dir = std::env::temp_dir().join(format!("hopla-missing-tool-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    copy(&repo().join("catalog/fixtures/bin-minimal"), &dir);
    // PATH holds only `diff` (the preview needs it), so sccache is missing even where installed.
    let empty = dir.join("empty-path");
    fs::create_dir_all(&empty).unwrap();
    let diff = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join("diff"))
        .find(|p| p.is_file())
        .expect("diff in PATH");
    std::os::unix::fs::symlink(diff, empty.join("diff")).unwrap();
    // No reviews: a block (HCS-052) would be refused before the missing tool.
    let cat = unreviewed_catalog("hcs031");
    let run = |args: &[&str]| {
        bin()
            .args(args)
            .current_dir(&dir)
            .env("HOPLA_CATALOG", &cat)
            .env("PATH", &empty)
            .output()
            .unwrap()
    };
    // --allow-unproven: this test is about HCS-031, not the status gate.
    let out = run(&["apply", "rust-sccache-local", "--yes", "--allow-unproven"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    assert!(
        err.contains("needs sccache, which is not installed") && err.contains("HCS-031"),
        "{err}"
    );
    assert!(!dir.join(".cargo").exists() && !dir.join(".hopla").exists());
    // The dry run says so too.
    let out = run(&["apply", "rust-sccache-local"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("--yes refuses until it is"));
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&cat).unwrap();
}

#[cfg(unix)]
#[test]
fn a_linked_workflows_directory_is_refused_and_nothing_outside_changes_hcs028() {
    let p = project("linked-dir");
    let outside = p.with_file_name(format!(
        "{}-outside",
        p.file_name().unwrap().to_string_lossy()
    ));
    let _ = fs::remove_dir_all(&outside);
    fs::rename(p.join(".github"), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, p.join(".github")).unwrap();
    let before = read_all(&outside);
    let o = hopla_unproven(
        &p,
        &["apply", ID, "--yes", "--no-verify", "--allow-unproven"],
    );
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("HCS-028"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(
        read_all(&outside),
        before,
        "the linked directory is untouched"
    );
    fs::remove_dir_all(&p).unwrap();
    fs::remove_dir_all(&outside).unwrap();
}

#[test]
fn a_recipe_is_refused_off_its_systems_and_below_its_rustc_hcs006_hcs007() {
    let p = project("applies");
    let cat = unreviewed_catalog("applies");
    let hopla = |args: &[&str]| {
        bin()
            .args(args)
            .current_dir(&p)
            .env("HOPLA_CATALOG", &cat)
            .output()
            .unwrap()
    };
    // The project pins a toolchain older than the recipe's minimum (rust-cache: >=1.70).
    fs::write(
        p.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"1.60.0\"\n",
    )
    .unwrap();
    let before = read_all(&p);
    let o = hopla(&["apply", ID, "--yes", "--allow-unproven"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        !o.status.success() && err.contains("HCS-007") && err.contains("1.60.0"),
        "{err}"
    );
    assert_eq!(read_all(&p), before);

    // A system the recipe is not proven on: refused before the status gate, dry run included.
    fs::remove_file(p.join("rust-toolchain.toml")).unwrap();
    let other = ["linux", "macos", "windows"]
        .into_iter()
        .find(|s| *s != std::env::consts::OS)
        .unwrap();
    let f = cat.join(format!("recipes/{ID}.toml"));
    let mut t = fs::read_to_string(&f).unwrap();
    let start = t.find("os = [").unwrap();
    let end = start + t[start..].find(']').unwrap() + 1;
    t.replace_range(start..end, &format!("os = [\"{other}\"]"));
    fs::write(&f, t).unwrap();
    let before = read_all(&p);
    let o = hopla(&["apply", ID]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        !o.status.success() && err.contains("HCS-006") && err.contains(other),
        "{err}"
    );
    assert_eq!(read_all(&p), before);
    fs::remove_dir_all(&p).unwrap();
    fs::remove_dir_all(&cat).unwrap();
}

#[test]
fn a_blocked_recipe_is_never_applied_even_unproven_allowed_hcs052() {
    use sha2::{Digest, Sha256};
    let p = project("blocked");
    let cat = unreviewed_catalog("blocked");
    let sha = format!(
        "{:x}",
        Sha256::digest(fs::read(cat.join(format!("recipes/{ID}.toml"))).unwrap())
    );
    fs::create_dir_all(cat.join(format!("evidence/{ID}/reviews"))).unwrap();
    fs::write(
        cat.join(format!("evidence/{ID}/reviews/human-test.json")),
        format!(
            r#"{{"recipe_sha256": "{sha}", "reviewer": "human:test", "vendor": "human", "verdict": "block", "date": "2026-12-01", "findings": ["x"]}}"#
        ),
    )
    .unwrap();
    let hopla = |args: &[&str]| {
        bin()
            .args(args)
            .current_dir(&p)
            .env("HOPLA_CATALOG", &cat)
            .output()
            .unwrap()
    };
    let before = read_all(&p);
    let o = hopla(&["apply", ID]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success() && out.contains("--yes refuses it (HCS-052)"),
        "{out}"
    );
    let o = hopla(&["apply", ID, "--yes", "--allow-unproven"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        !o.status.success() && err.contains("blocked by human:test"),
        "{err}"
    );
    assert_eq!(read_all(&p), before, "nothing written");
    fs::remove_dir_all(&p).unwrap();
    fs::remove_dir_all(&cat).unwrap();
}
