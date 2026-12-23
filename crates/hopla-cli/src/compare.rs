//! `hopla compare` (HCS-071): clean builds of the user's own project, as-is and with the settings
//! of the recipes that apply (HCS-070), alternating, in throwaway target dirs. Writes nothing to
//! the project: making a gain permanent is `hopla apply`'s job.

use crate::catalog::Catalog;
use crate::evidence::Status;
use crate::recipe::Scenario;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

/// A recipe used in the measurement: its id and exactly what it measured (`bench.env`, and
/// `bench.config` as `cargo --config` arguments).
#[derive(Debug, PartialEq)]
pub struct Use {
    pub id: String,
    pub env: BTreeMap<String, String>,
    pub config: Vec<String>,
}

impl Use {
    /// Only changes the dev profile: does nothing for `--release` or `--profile`.
    fn dev_only(&self) -> bool {
        self.env.keys().all(|k| k.starts_with("CARGO_PROFILE_DEV_"))
            && self
                .config
                .iter()
                .filter(|a| *a != "--config")
                .all(|a| a.starts_with("profile.dev."))
    }
}

/// Why a local recipe is not used. Shown so the user knows what is missing.
#[derive(Debug, PartialEq)]
pub enum Skip {
    Unproven(String),
    Missing(String, String),
    AlreadySet(String, String),
    /// HCS-006/007: the reason, which names the recipe.
    NotOffered(String),
    /// HCS-052: a review blocks it.
    Blocked(String),
}

/// HCS-070: cargo recipes with a local benchmark env, status gate, tools in PATH, detect true,
/// and no variable already set by the user (an explicit choice is kept).
pub fn plan(
    cat: &Catalog,
    today: &str,
    root: &Path,
    allow_unproven: bool,
    env: &dyn Fn(&str) -> Option<String>,
    in_path: &dyn Fn(&str) -> bool,
) -> Result<(Vec<Use>, Vec<Skip>)> {
    let (mut uses, mut skips) = (Vec::new(), Vec::new());
    let rustc = crate::recipe::project_rustc(root);
    for e in &cat.entries {
        let r = &e.recipe;
        let Some(bench) = &r.bench else { continue };
        let local = bench
            .scenarios
            .iter()
            .any(|s| matches!(s, Scenario::Cold | Scenario::Warm | Scenario::Incremental));
        if r.applies.tool != "cargo" || (bench.env.is_empty() && bench.config.is_empty()) || !local
        {
            continue;
        }
        if !crate::ops::detect(root, &r.detect, env)? {
            continue;
        }
        if let Some(why) = r.not_offered(std::env::consts::OS, rustc) {
            skips.push(Skip::NotOffered(why));
            continue;
        }
        let status = cat.assess(e, today).status;
        if cat.block(e, today).is_some() {
            skips.push(Skip::Blocked(r.id.clone()));
            continue;
        }
        if !(status == Status::Verified || allow_unproven && status == Status::Tested) {
            if status == Status::Tested {
                skips.push(Skip::Unproven(r.id.clone()));
            }
            continue;
        }
        if let Some(t) = r.requires.iter().find(|t| !in_path(t)) {
            skips.push(Skip::Missing(r.id.clone(), t.clone()));
            continue;
        }
        if let Some(k) = bench.env.keys().find(|k| env(k).is_some()) {
            skips.push(Skip::AlreadySet(r.id.clone(), k.clone()));
            continue;
        }
        uses.push(Use {
            id: r.id.clone(),
            env: bench.env.clone(),
            config: bench.cargo_config_args(),
        });
    }
    Ok((uses, skips))
}

/// One clean `cargo build` in its own target dir; returns (seconds, success).
fn clean_build(
    root: &Path,
    args: &[String],
    env: &[(&String, &String)],
    config: &[String],
    target: &Path,
) -> Result<(f64, bool)> {
    let _ = fs::remove_dir_all(target);
    let mut cmd = Command::new("cargo");
    cmd.arg("build")
        .arg("--quiet")
        .args(config)
        .args(args)
        .current_dir(root)
        .env("CARGO_TARGET_DIR", target);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let t0 = Instant::now();
    let st = cmd.status().context("`cargo` is needed (HCS-071)")?;
    Ok((t0.elapsed().as_secs_f64(), st.success()))
}

/// Where Cargo keeps the lock file of the project at `root`: the workspace root.
fn lock_path(root: &Path) -> Option<PathBuf> {
    let out = Command::new("cargo")
        .args(["locate-project", "--workspace", "--message-format", "plain"])
        .current_dir(root)
        .output()
        .ok()?;
    let manifest = String::from_utf8(out.stdout)
        .ok()
        .filter(|_| out.status.success())?;
    Some(Path::new(manifest.trim()).parent()?.join("Cargo.lock"))
}

/// On drop, removes what the measurement created: the throwaway target dirs, and the
/// Cargo.lock that `cargo build` writes into a project that had none. Covers every exit path.
struct Cleanup {
    dirs: PathBuf,
    new_lock: Option<PathBuf>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dirs);
        if let Some(lock) = &self.new_lock {
            let _ = fs::remove_file(lock);
        }
    }
}

/// `hopla compare` (HCS-071): clean builds as-is and with the HCS-070 settings, alternating,
/// in throwaway target dirs. A measurement on the user's own project and machine.
pub fn compare(
    cat: &Catalog,
    today: &str,
    path: &Path,
    allow_unproven: bool,
    runs: usize,
    args: &[String],
) -> Result<ExitCode> {
    let root = path
        .canonicalize()
        .with_context(|| format!("path not found: {}", path.display()))?;
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    // Settings are read at the workspace root (HCS-029); builds run where the user asked.
    let (mut uses, skips) = plan(
        cat,
        today,
        &crate::ops::project_root(&root)?,
        allow_unproven,
        &env,
        &crate::check::in_path,
    )?;
    // A recipe that only changes the dev profile does nothing for --release or --profile: not claimed.
    if args
        .iter()
        .any(|a| a == "--release" || a == "-r" || a.starts_with("--profile"))
    {
        uses.retain(|u| !u.dev_only());
    }
    for s in &skips {
        match s {
            Skip::Unproven(id) => eprintln!(
                "hopla: {id} not used: tested, gain not proven yet (--allow-unproven to include it)"
            ),
            Skip::Missing(id, t) => eprintln!(
                "hopla: {id} not used: `{t}` is not installed{}",
                install_hint(t)
            ),
            Skip::AlreadySet(id, k) => eprintln!("hopla: {id} not used: {k} is already set"),
            Skip::NotOffered(why) => eprintln!("hopla: not used: {why}"),
            Skip::Blocked(id) => eprintln!(
                "hopla: {id} not used: a review blocks it (`hopla catalog status` shows why)"
            ),
        }
    }
    if uses.is_empty() {
        let why = if skips.iter().any(|s| matches!(s, Skip::Unproven(_))) {
            " (tested recipes need --allow-unproven)"
        } else {
            ""
        };
        anyhow::bail!("HCS-071: no recipe applies to this project{why}: nothing to compare");
    }
    let vars: Vec<(&String, &String)> = uses.iter().flat_map(|u| u.env.iter()).collect();
    let config: Vec<String> = uses.iter().flat_map(|u| u.config.iter().cloned()).collect();
    let ids: Vec<&str> = uses.iter().map(|u| u.id.as_str()).collect();
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::ops::home().map(|h| h.join(".cache")))
        .context("no home directory: set XDG_CACHE_HOME")?
        .join("hopla/compare");
    let (ta, tb) = (base.join("as-is"), base.join("with-recipes"));
    let cleanup = Cleanup {
        dirs: base.clone(),
        new_lock: lock_path(&root).filter(|l| !l.exists()),
    };
    eprintln!(
        "hopla compare: {} clean build(s) of each, alternating, plus one warm-up each (fills caches).
With: {}
Target dirs: {} (deleted at the end)",
        runs,
        ids.join(", "),
        base.display()
    );
    let mut a = Vec::new();
    let mut b = Vec::new();
    for i in 0..=runs {
        let (x, okx) = clean_build(&root, args, &[], &[], &ta)?;
        let (y, oky) = clean_build(&root, args, &vars, &config, &tb)?;
        if !(okx && oky) {
            anyhow::bail!("HCS-071: a build failed: fix `cargo build` first");
        }
        if i == 0 {
            eprintln!("warm-up: as-is {x:.1} s, with the recipes {y:.1} s (not counted)");
        } else {
            eprintln!("run {i}: as-is {x:.1} s, with the recipes {y:.1} s");
            a.push(x);
            b.push(y);
        }
    }
    drop(cleanup);
    let med = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        let n = v.len();
        if n % 2 == 1 {
            v[n / 2]
        } else {
            (v[n / 2 - 1] + v[n / 2]) / 2.0
        }
    };
    let (ma, mb) = (med(&mut a), med(&mut b));
    println!(
        "\nClean build of {}: {ma:.1} s as-is, {mb:.1} s with the recipes ({:+.1} %), median of {runs} run(s), this machine.",
        root.file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        (mb / ma - 1.0) * 100.0
    );
    // `med` sorted both lists: first and last are the range.
    println!(
        "Range: {:.1} to {:.1} s as-is, {:.1} to {:.1} s with the recipes.",
        a[0],
        a[a.len() - 1],
        b[0],
        b[b.len() - 1]
    );
    let v = verdict(&a, &b);
    println!("{}", v.text());
    // Applying is suggested only once this machine shows the gain.
    if v == Verdict::Faster {
        println!("To keep it, for every cargo command, the IDE and CI (shows the diff first):");
        for id in &ids {
            println!("  hopla apply {id}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// What the runs can tell (HCS-071). A difference is called only when every run of one variant
/// beats every run of the other, with at least 3 runs each: when nothing changed, 3 runs each
/// come out fully apart in one given direction 1 time in 20.
#[derive(Debug, PartialEq)]
enum Verdict {
    Few,
    Faster,
    Slower,
    Overlap,
}

impl Verdict {
    fn text(&self) -> &'static str {
        match self {
            Verdict::Few => {
                "With fewer than 3 runs of each, a gain cannot be told from noise: rerun with --runs 3 or more."
            }
            Verdict::Faster => {
                "Every run with the recipes was faster than every run as-is: a clear gain on this machine."
            }
            Verdict::Slower => {
                "Every run with the recipes was slower than every run as-is: these recipes do not help this project here."
            }
            Verdict::Overlap => {
                "The ranges overlap: the difference is within this machine's noise. Rerun with --runs 5 or more."
            }
        }
    }
}

fn verdict(as_is: &[f64], with: &[f64]) -> Verdict {
    if as_is.len() < 3 || with.len() < 3 {
        return Verdict::Few;
    }
    let max = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
    if max(with) < min(as_is) {
        Verdict::Faster
    } else if min(with) > max(as_is) {
        Verdict::Slower
    } else {
        Verdict::Overlap
    }
}

/// Install command for a required tool, when a safe, official one is known.
fn install_hint(tool: &str) -> &'static str {
    match tool {
        "sccache" => " (install it: cargo install sccache --locked)",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn plan_uses_measured_settings_only_when_allowed_hcs070() {
        // A copy without reviews: no block (HCS-052) and no verified recipe, whatever the
        // repository's reviews say today.
        fn copy(src: &Path, dst: &Path) {
            std::fs::create_dir_all(dst).unwrap();
            for e in std::fs::read_dir(src).unwrap().flatten() {
                let to = dst.join(e.file_name());
                if e.file_name() == "reviews" {
                    continue;
                }
                if e.path().is_dir() {
                    copy(&e.path(), &to);
                } else {
                    std::fs::copy(e.path(), &to).unwrap();
                }
            }
        }
        let dir = std::env::temp_dir().join(format!("hopla-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        copy(&repo().join("catalog"), &dir);
        // Elsewhere than Linux, offered on this system (HCS-006) with the Linux evidence standing
        // in for its own, hashes moved along: the test is about HCS-070, the same on every system.
        let host = std::env::consts::OS;
        let name = match host {
            "macos" => "Darwin",
            "windows" => "Windows",
            _ => "Linux",
        };
        for e in std::fs::read_dir(dir.join("recipes")).unwrap().flatten() {
            if host == "linux" {
                break;
            }
            let old = std::fs::read_to_string(e.path()).unwrap();
            let start = old.find("os = [").unwrap();
            let end = start + old[start..].find(']').unwrap() + 1;
            let mut new = old.clone();
            new.replace_range(start..end, &format!(r#"os = ["{host}"]"#));
            std::fs::write(e.path(), &new).unwrap();
            let (o, n) = (
                crate::catalog::sha256(old.as_bytes()),
                crate::catalog::sha256(new.as_bytes()),
            );
            let ev = dir.join("evidence").join(e.path().file_stem().unwrap());
            if let Ok(t) = std::fs::read_to_string(ev.join("sources.json")) {
                std::fs::write(ev.join("sources.json"), t.replace(&o, &n)).unwrap();
            }
            if let Ok(t) = std::fs::read_to_string(ev.join("roundtrip.json")) {
                let to = ev.join(crate::evidence::roundtrip_file(host));
                std::fs::write(to, t.replace(&o, &n)).unwrap();
            }
            for b in std::fs::read_dir(ev.join("bench"))
                .into_iter()
                .flatten()
                .flatten()
            {
                let t = std::fs::read_to_string(b.path()).unwrap();
                let t = t.replace("\"os\": \"Linux", &format!("\"os\": \"{name}"));
                std::fs::write(b.path(), t).unwrap();
            }
        }
        let cat = Catalog::load(&dir).unwrap();
        let today = "2026-12-20";
        let fx = repo().join("catalog/fixtures/bin-minimal");
        let none = |_: &str| None;
        // The test is about these two recipes; the catalog's other recipes are ignored.
        let both = ["rust-dev-debuginfo-reduce", "rust-sccache-local"];
        let ids = |u: &[Use]| {
            u.iter()
                .map(|x| x.id.clone())
                .filter(|i| both.contains(&i.as_str()))
                .collect::<Vec<_>>()
        };
        let mine = |s: Vec<Skip>| {
            s.into_iter()
                .filter(|k| match k {
                    Skip::Unproven(i) | Skip::Missing(i, _) | Skip::AlreadySet(i, _) => {
                        both.contains(&i.as_str())
                    }
                    Skip::NotOffered(_) | Skip::Blocked(_) => false,
                })
                .collect::<Vec<_>>()
        };

        // Without opt-in: only verified recipes are used, the others are reported.
        // (Independent of the catalog's actual status, which changes with evidence.)
        let verified =
            |id: &str| cat.assess(cat.get(id).unwrap(), today).status == Status::Verified;
        let (u, s) = plan(&cat, today, &fx, false, &none, &|_| true).unwrap();
        let want: Vec<_> = both.iter().copied().filter(|i| verified(i)).collect();
        assert_eq!(ids(&u), want);
        let unproven: Vec<_> = both
            .iter()
            .filter(|i| !verified(i))
            .map(|i| Skip::Unproven(i.to_string()))
            .collect();
        assert_eq!(mine(s), unproven);

        // Opt-in: exactly the benchmark env of each recipe.
        let (u, _) = plan(&cat, today, &fx, true, &none, &|_| true).unwrap();
        assert_eq!(ids(&u), ["rust-dev-debuginfo-reduce", "rust-sccache-local"]);
        let sccache = u.iter().find(|x| x.id == "rust-sccache-local").unwrap();
        assert_eq!(sccache.env["RUSTC_WRAPPER"], "sccache");

        // Missing tool, or a variable the user already set: that recipe is skipped.
        let (u, s) = plan(&cat, today, &fx, true, &none, &|_| false).unwrap();
        assert_eq!(ids(&u), ["rust-dev-debuginfo-reduce"]);
        assert_eq!(
            mine(s),
            [Skip::Missing("rust-sccache-local".into(), "sccache".into())]
        );
        let set = |k: &str| (k == "CARGO_PROFILE_DEV_DEBUG").then(|| "full".to_string());
        let (u, _) = plan(&cat, today, &fx, true, &set, &|_| true).unwrap();
        assert_eq!(ids(&u), ["rust-sccache-local"]);

        // A project that already has the setting: detect is false, nothing to do.
        let opt = repo().join("catalog/fixtures/bin-optimized");
        let (u, _) = plan(&cat, today, &opt, true, &none, &|_| true).unwrap();
        assert!(!ids(&u).contains(&"rust-dev-debuginfo-reduce".to_string()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn compare_calls_a_difference_only_when_the_runs_do_not_overlap_hcs071() {
        assert_eq!(
            verdict(&[10.0, 11.0, 12.0], &[7.0, 8.0, 9.0]),
            Verdict::Faster
        );
        assert_eq!(
            verdict(&[10.0, 11.0, 12.0], &[13.0, 14.0, 15.0]),
            Verdict::Slower
        );
        assert_eq!(
            verdict(&[10.0, 11.0, 12.0], &[9.0, 10.5, 13.0]),
            Verdict::Overlap
        );
        // A tie is not a gain.
        assert_eq!(
            verdict(&[10.0, 11.0, 12.0], &[8.0, 9.0, 10.0]),
            Verdict::Overlap
        );
        // One or two runs never call a gain, however far apart.
        assert_eq!(verdict(&[60.0], &[10.0]), Verdict::Few);
        assert_eq!(verdict(&[60.0, 61.0], &[10.0, 11.0]), Verdict::Few);
    }

    #[test]
    fn compare_leaves_no_new_file_in_the_project_hcs071() {
        let dir = std::env::temp_dir().join(format!("hopla-cleanup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        let fx = repo().join("catalog/fixtures/bin-minimal");
        fs::copy(fx.join("Cargo.toml"), dir.join("Cargo.toml")).unwrap();
        fs::copy(fx.join("src/main.rs"), dir.join("src/main.rs")).unwrap();
        let lock = lock_path(&dir).unwrap();
        // Same place, whatever form the system gives the path (Windows: short names, `\\?\`).
        assert_eq!(lock.file_name().unwrap(), "Cargo.lock");
        assert_eq!(
            lock.parent().unwrap().canonicalize().unwrap(),
            dir.canonicalize().unwrap()
        );
        // No lock before the measurement: the one the builds write is removed, with the target dirs.
        let targets = dir.join("targets");
        let c = Cleanup {
            dirs: targets.clone(),
            new_lock: Some(lock.clone()).filter(|l| !l.exists()),
        };
        fs::create_dir_all(&targets).unwrap();
        fs::write(&lock, "# written by cargo build\n").unwrap();
        drop(c);
        assert!(!lock.exists() && !targets.exists());
        // A lock the project already had is kept.
        fs::write(&lock, "# the project's own\n").unwrap();
        drop(Cleanup {
            dirs: targets,
            new_lock: Some(lock.clone()).filter(|l| !l.exists()),
        });
        assert!(lock.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
