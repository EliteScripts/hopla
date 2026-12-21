//! Local, read-only audit of a Cargo project. Nothing is modified, nothing leaves the machine.
//! Only build configuration is read: Cargo.toml, .cargo/config(.toml), Dockerfile*, .github/workflows/*.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Suggestion,
    Warning,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub id: &'static str,
    pub severity: Severity,
    pub title: String,
    pub evidence: String,
    /// Catalog (or backlog) recipe to look at.
    pub recipe: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub project: String,
    pub rustc: Option<String>,
    pub workspace_members: usize,
    /// Measured bytes, not an estimate.
    pub target_size_bytes: Option<u64>,
    pub findings: Vec<Finding>,
}

fn read_toml(path: &Path) -> Option<toml::Value> {
    fs::read_to_string(path)
        .ok()?
        .parse::<toml::Table>()
        .ok()
        .map(toml::Value::Table)
}

fn get<'a>(v: &'a toml::Value, keys: &[&str]) -> Option<&'a toml::Value> {
    keys.iter().try_fold(v, |acc, k| acc.get(k))
}

/// Cargo configs by priority: project dir and its parents, then $CARGO_HOME/config.toml.
/// Each entry keeps the dir containing `.cargo/` (base for relative paths).
fn cargo_configs(root: &Path) -> Vec<(PathBuf, toml::Value)> {
    let mut out = Vec::new();
    let read = |dir: &Path| {
        ["config.toml", "config"]
            .iter()
            .map(|n| dir.join(n))
            .find(|p| p.is_file())
            .and_then(|p| read_toml(&p))
    };
    for dir in root.ancestors() {
        if let Some(v) = read(&dir.join(".cargo")) {
            out.push((dir.to_path_buf(), v));
        }
    }
    let home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")));
    if let Some(h) = home {
        // Do not read ~/.cargo twice when the project is under $HOME.
        if !out.iter().any(|(d, _)| d.join(".cargo") == h) {
            if let Some(v) = read(&h) {
                out.push((h.parent().map(Path::to_path_buf).unwrap_or_default(), v));
            }
        }
    }
    out
}

fn cfg_get<'a>(
    cfgs: &'a [(PathBuf, toml::Value)],
    keys: &[&str],
) -> Option<(&'a Path, &'a toml::Value)> {
    cfgs.iter()
        .find_map(|(d, v)| get(v, keys).map(|x| (d.as_path(), x)))
}

fn in_path(bin: &str) -> bool {
    env::var_os("PATH").is_some_and(|p| env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

/// Directory size, symlinks not followed.
fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(|e| e.ok())
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

fn files_matching(dir: &Path, pred: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(&pred))
        .collect();
    v.sort();
    v
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

fn human(bytes: u64) -> String {
    const U: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", U[i])
}

/// Deliberately conservative text heuristic: when in doubt, it is a release.
pub(crate) fn is_release_workflow(name: &str, txt: &str) -> bool {
    let lname = name.to_lowercase();
    if lname.contains("release") || lname.contains("publish") || lname.contains("deploy") {
        return true;
    }
    // `on:` section only (up to the next top-level key).
    let on: String = txt
        .lines()
        .skip_while(|l| !l.starts_with("on:"))
        .take_while(|l| {
            l.starts_with("on:")
                || l.starts_with(' ')
                || l.starts_with('\t')
                || l.trim().is_empty()
                || l.trim_start().starts_with('#')
        })
        .collect::<Vec<_>>()
        .join("\n");
    let dev = ["pull_request", "branches", "schedule", "merge_group"]
        .iter()
        .any(|k| on.contains(k))
        || on.trim() == "on: push"
        || on.contains("on: [push");
    let rel = on.contains("tags") || on.contains("release") || on.contains("workflow_dispatch");
    rel && !dev
}

pub fn run(root: &Path, measure_target: bool) -> Result<Report> {
    let root = root
        .canonicalize()
        .with_context(|| format!("path not found: {}", root.display()))?;
    let manifest_path = root.join("Cargo.toml");
    if !manifest_path.is_file() {
        bail!(
            "no Cargo.toml in {}: HOPLA v1 supports Cargo projects only",
            root.display()
        );
    }
    let manifest = read_toml(&manifest_path).context("Cargo.toml illisible ou invalide")?;
    let cfgs = cargo_configs(&root);
    let mut f = Vec::new();

    // rustc runs outside the project so a rust-toolchain.toml cannot trigger a download.
    let rustc = Command::new("rustc")
        .arg("-V")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());

    let members = get(&manifest, &["workspace", "members"])
        .and_then(|m| m.as_array())
        .map_or(0, |a| a.len());

    // Cargo.lock: reproducible builds and effective CI cache keys.
    let lock = root.join("Cargo.lock").is_file();
    if !lock {
        f.push(Finding {
            id: "cargo-lock-missing",
            severity: Severity::Warning,
            title: "Cargo.lock missing".into(),
            evidence: "no Cargo.lock at root: builds and CI cache keys are not reproducible".into(),
            recipe: None,
        });
    }

    // Compiler cache: env var or build.rustc-wrapper.
    let env_wrapper = env::var("RUSTC_WRAPPER").ok().filter(|s| !s.is_empty());
    let cfg_wrapper = cfg_get(&cfgs, &["build", "rustc-wrapper"])
        .and_then(|(_, v)| v.as_str())
        .map(String::from);
    match env_wrapper.or(cfg_wrapper) {
        None => f.push(Finding { id: "no-compiler-cache", severity: Severity::Suggestion, title: "No compiler cache (rustc-wrapper) configured".into(), evidence: "neither RUSTC_WRAPPER nor build.rustc-wrapper in Cargo configs (project, parents, $CARGO_HOME)".into(), recipe: Some("rust-sccache-local") }),
        Some(w) => {
            let bin = Path::new(&w).file_name().and_then(|n| n.to_str()).unwrap_or(&w).to_string();
            if !Path::new(&w).is_file() && !in_path(&bin) {
                f.push(Finding { id: "wrapper-missing", severity: Severity::Warning, title: format!("rustc-wrapper `{w}` not found"), evidence: "configured wrapper is neither an existing path nor in PATH: cargo will fail".into(), recipe: Some("rust-sccache-local") });
            } else {
                f.push(Finding { id: "compiler-cache", severity: Severity::Info, title: format!("Compiler cache active: {w}"), evidence: "rustc-wrapper configured".into(), recipe: None });
            }
        }
    }

    // Dev profile debuginfo level.
    match get(&manifest, &["profile", "dev", "debug"]) {
        None => f.push(Finding {
            id: "dev-debuginfo-default",
            severity: Severity::Suggestion,
            title: "Dev profile emits full debuginfo (default)".into(),
            evidence: "[profile.dev] debug not set in Cargo.toml".into(),
            recipe: Some("rust-dev-debuginfo-reduce"),
        }),
        Some(v) => f.push(Finding {
            id: "dev-debuginfo",
            severity: Severity::Info,
            title: format!("Dev profile: debug = {v}"),
            evidence: "set explicitly".into(),
            recipe: None,
        }),
    }

    // Linker: reported, not judged (depends on target and version).
    let linker_cfg = {
        let rustflags = env::var("RUSTFLAGS")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| cfg_get(&cfgs, &["build", "rustflags"]).map(|(_, v)| v.to_string()))
            .unwrap_or_default();
        let target_linker = cfgs
            .iter()
            .filter_map(|(_, c)| get(c, &["target"]).and_then(|t| t.as_table()))
            .flat_map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.get("linker").map(|l| format!("{k}: {l}")))
            })
            .collect::<Vec<_>>()
            .join(", ");
        Some(format!("{rustflags} {target_linker}").trim().to_string())
    };
    // Only an override is worth reporting: the default (rust-lld on x86_64 Linux since Rust 1.90)
    // is already fast, and no linker recipe has been proven better yet.
    if let Some(s) = linker_cfg.filter(|s| !s.is_empty()) {
        f.push(Finding {
            id: "linker",
            severity: Severity::Info,
            title: "Linker override".into(),
            evidence: s,
            recipe: None,
        });
    }

    // Docker: cargo-chef or BuildKit cache mounts.
    for df in files_matching(&root, |n| {
        n.starts_with("Dockerfile") || n.ends_with(".Dockerfile")
    }) {
        let txt = fs::read_to_string(&df).unwrap_or_default();
        if txt.contains("cargo build")
            && !txt.contains("cargo chef")
            && !txt.contains("--mount=type=cache")
        {
            f.push(Finding {
                id: "docker-no-dep-cache",
                severity: Severity::Suggestion,
                title: format!(
                    "{} rebuilds all dependencies on every code change",
                    rel(&root, &df)
                ),
                evidence: "cargo build sans cargo-chef ni --mount=type=cache".into(),
                recipe: Some("rust-docker-cargo-chef"),
            });
        }
    }

    // GitHub Actions: cache and incremental compilation.
    let wf_dir = root.join(".github/workflows");
    for wf in files_matching(&wf_dir, |n| n.ends_with(".yml") || n.ends_with(".yaml")) {
        let txt = fs::read_to_string(&wf).unwrap_or_default();
        if !txt.contains("cargo ") {
            continue;
        }
        let name = rel(&root, &wf);
        // Release workflow (tags, manual-only, explicit name): never suggest a cache there,
        // it is a known cache-poisoning vector.
        if is_release_workflow(&name, &txt) {
            f.push(Finding {
                id: "ci-release-no-cache-ok",
                severity: Severity::Info,
                title: format!("{name}: release workflow, no cache recommended"),
                evidence: "triggered by tag, release or manually: clean build preferred".into(),
                recipe: None,
            });
            continue;
        }
        let rust_cache = txt.contains("Swatinem/rust-cache");
        if !rust_cache && !txt.contains("actions/cache") && !txt.contains("sccache") {
            f.push(Finding {
                id: "ci-no-cache",
                severity: Severity::Suggestion,
                title: format!("{name}: no Cargo cache in CI"),
                evidence: "none of Swatinem/rust-cache, actions/cache, sccache".into(),
                recipe: Some("rust-ci-rust-cache"),
            });
        }
        // rust-cache already disables incremental; otherwise report it.
        if !rust_cache && !txt.contains("CARGO_INCREMENTAL") {
            f.push(Finding {
                id: "ci-incremental",
                severity: Severity::Info,
                title: format!("{name}: incremental compilation not disabled in CI"),
                // Measured alone on GitHub runners (typos, run 50610805324): no significant gain.
                evidence: "CARGO_INCREMENTAL absent; rust-cache sets it to 0. Alone, no significant gain measured".into(),
                recipe: None,
            });
        }
        if txt.contains("cargo test") && !txt.contains("nextest") {
            f.push(Finding {
                id: "ci-tests-runner",
                severity: Severity::Info,
                title: format!("{name}: tests run with cargo test"),
                evidence: "cargo-nextest not used; gain must be measured on this project".into(),
                recipe: Some("rust-nextest"),
            });
        }
    }

    // target dir: measured disk usage.
    // Cargo priority: CARGO_TARGET_DIR, then build.target-dir (relative to the parent of .cargo/).
    let (target, shared) = match env::var_os("CARGO_TARGET_DIR").filter(|s| !s.is_empty()) {
        Some(t) => (root.join(t), true),
        None => match cfg_get(&cfgs, &["build", "target-dir"])
            .and_then(|(d, v)| v.as_str().map(|s| d.join(s)))
        {
            Some(t) => {
                let shared = !t.starts_with(&root);
                (t, shared)
            }
            None => (root.join("target"), false),
        },
    };
    let target_size_bytes = (measure_target && target.is_dir()).then(|| dir_size(&target));
    if let Some(sz) = target_size_bytes {
        let sev = if sz > 10 * 1024 * 1024 * 1024 {
            Severity::Suggestion
        } else {
            Severity::Info
        };
        let scope = if shared {
            " (shared target dir: size of every project using it)"
        } else {
            ""
        };
        f.push(Finding {
            id: "target-size",
            severity: sev,
            title: format!("{} uses {}", target.display(), human(sz)),
            evidence: format!("{sz} bytes measured{scope}"),
            recipe: Some("rust-target-cleanup"),
        });
    }

    Ok(Report {
        project: root.display().to_string(),
        rustc,
        workspace_members: members,
        target_size_bytes,
        findings: f,
    })
}

/// `label` describes a finding's recipe; `None` (not in this catalog) prints no recipe line.
pub fn print_text(r: &Report, label: impl Fn(&str) -> Option<String>) {
    println!("Project : {}", r.project);
    println!("rustc   : {}", r.rustc.as_deref().unwrap_or("not found"));
    if r.workspace_members > 0 {
        println!("Workspace: {} members", r.workspace_members);
    }
    println!();
    for f in &r.findings {
        let tag = match f.severity {
            Severity::Info => "info",
            Severity::Suggestion => "SUGG",
            Severity::Warning => "WARN",
        };
        println!("[{tag}] {} — {}", f.title, f.evidence);
        if let Some(l) = f.recipe.and_then(&label) {
            println!("       recipe: {l}");
        }
    }
}
