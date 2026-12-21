//! `hopla build` (HCS-070): `cargo build` with the measured settings of the applicable recipes,
//! for this process only. Nothing is written to the project; build times stay on this machine.

use crate::catalog::Catalog;
use crate::evidence::Status;
use crate::recipe::Scenario;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// A recipe used for one build: its id and exactly what it measured (`bench.env`, and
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
        let status = cat.assess(e, today).status;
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

#[derive(Serialize, Deserialize)]
struct Record {
    unix: u64,
    project: String,
    args: Vec<String>,
    seconds: f64,
    ok: bool,
    recipes: Vec<String>,
}

/// Local history file: $XDG_DATA_HOME/hopla/builds.jsonl, else ~/.local/share/hopla/builds.jsonl.
fn history() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("hopla/builds.jsonl"))
}

pub fn build(
    cat: &Catalog,
    today: &str,
    path: &Path,
    allow_unproven: bool,
    args: &[String],
) -> Result<ExitCode> {
    let root = path
        .canonicalize()
        .with_context(|| format!("path not found: {}", path.display()))?;
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (mut uses, skips) = plan(
        cat,
        today,
        &root,
        allow_unproven,
        &env,
        &crate::check::in_path,
    )?;
    // A recipe that only sets dev-profile variables does nothing for --release or --profile: not claimed.
    if args
        .iter()
        .any(|a| a == "--release" || a == "-r" || a.starts_with("--profile"))
    {
        uses.retain(|u| !u.dev_only());
    }
    for s in &skips {
        match s {
            Skip::Unproven(id) => eprintln!(
                "hopla: {id} not used: tested, gain not proven (--allow-unproven or HOPLA_ALLOW_UNPROVEN=1)"
            ),
            Skip::Missing(id, t) => eprintln!(
                "hopla: {id} not used: `{t}` is not installed{}",
                install_hint(t)
            ),
            Skip::AlreadySet(id, k) => eprintln!("hopla: {id} not used: {k} is already set"),
        }
    }
    let mut cmd = Command::new("cargo");
    cmd.arg("build");
    for u in &uses {
        for (k, v) in &u.env {
            eprintln!("hopla: {} -> {k}={v}", u.id);
            cmd.env(k, v);
        }
        for c in u.config.chunks(2) {
            eprintln!("hopla: {} -> {}", u.id, c.join(" "));
        }
        cmd.args(&u.config);
    }
    cmd.args(args).current_dir(&root);
    let t0 = Instant::now();
    let st = cmd.status().context("`cargo` is needed (HCS-070)")?;
    let secs = t0.elapsed().as_secs_f64();
    let ids: Vec<String> = uses.iter().map(|u| u.id.clone()).collect();
    eprintln!(
        "hopla: {} in {secs:.1} s with {}. Undo: just run cargo build.",
        if st.success() { "built" } else { "failed" },
        if ids.is_empty() {
            "no recipe".into()
        } else {
            ids.join(", ")
        }
    );
    // A history write failure never fails the build.
    if let Some(h) = history() {
        let rec = Record {
            unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            project: root.display().to_string(),
            args: args.to_vec(),
            seconds: (secs * 1000.0).round() / 1000.0,
            ok: st.success(),
            recipes: ids,
        };
        let w = h.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| {
            let mut f = fs::OpenOptions::new().create(true).append(true).open(&h)?;
            writeln!(f, "{}", serde_json::to_string(&rec).unwrap_or_default())
        });
        if let Err(e) = w {
            eprintln!("hopla: history not written ({}): {e}", h.display());
        }
    }
    Ok(match st.code() {
        Some(0) => ExitCode::SUCCESS,
        Some(c) => ExitCode::from(u8::try_from(c).unwrap_or(1)),
        None => ExitCode::FAILURE,
    })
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

/// `hopla compare` (HCS-071): clean builds as-is and with `hopla build`'s settings, alternating,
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
    let (uses, skips) = plan(
        cat,
        today,
        &root,
        allow_unproven,
        &env,
        &crate::check::in_path,
    )?;
    if uses.is_empty() {
        let why = if skips.iter().any(|s| matches!(s, Skip::Unproven(_))) {
            " (tested recipes need --allow-unproven or HOPLA_ALLOW_UNPROVEN=1)"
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
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .context("no HOME")?
        .join("hopla/compare");
    let (ta, tb) = (base.join("as-is"), base.join("hopla"));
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
            let _ = fs::remove_dir_all(&base);
            anyhow::bail!("HCS-071: a build failed: fix `cargo build` first");
        }
        if i == 0 {
            eprintln!("warm-up: as-is {x:.1} s, hopla {y:.1} s (not counted)");
        } else {
            eprintln!("run {i}: as-is {x:.1} s, hopla {y:.1} s");
            a.push(x);
            b.push(y);
        }
    }
    let _ = fs::remove_dir_all(&base);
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
        "\nClean build of {}: {ma:.1} s as-is, {mb:.1} s with hopla build ({:+.1} %), median of {runs} run(s), this machine.",
        root.file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        (mb / ma - 1.0) * 100.0
    );
    println!("Few runs on a busy machine are noisy: --runs 5 for a steadier figure.");
    Ok(ExitCode::SUCCESS)
}

/// `hopla stats`: builds per project from the local history. No saving is claimed here:
/// a saving needs a measurement without the recipes (catalog evidence or `demo/prove.sh`).
pub fn stats() -> Result<ExitCode> {
    let Some(h) = history().filter(|h| h.is_file()) else {
        println!("No build yet. Use `hopla build` instead of `cargo build`.");
        return Ok(ExitCode::SUCCESS);
    };
    let mut by: BTreeMap<String, Vec<Record>> = BTreeMap::new();
    for line in fs::read_to_string(&h)?.lines() {
        if let Ok(r) = serde_json::from_str::<Record>(line) {
            by.entry(r.project.clone()).or_default().push(r);
        }
    }
    for (p, rs) in &by {
        let ok: Vec<f64> = rs.iter().filter(|r| r.ok).map(|r| r.seconds).collect();
        let total: f64 = ok.iter().sum();
        let mut s = ok.clone();
        s.sort_by(f64::total_cmp);
        let med = if s.is_empty() { 0.0 } else { s[s.len() / 2] };
        let with = rs.iter().filter(|r| !r.recipes.is_empty()).count();
        println!(
            "{p}\n  {} build(s), {} with recipes, median {med:.1} s, total {:.1} min",
            rs.len(),
            with,
            total / 60.0
        );
    }
    println!("History: {} (local only)", h.display());
    Ok(ExitCode::SUCCESS)
}

/// Commande d'installation d'un outil requis, quand elle est sûre et connue (crate officielle).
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
    fn build_uses_measured_env_only_when_allowed_hcs070() {
        let cat = Catalog::load(&repo().join("catalog")).unwrap();
        let today = "2026-12-20";
        let fx = repo().join("catalog/fixtures/bin-minimal");
        let none = |_: &str| None;
        // Le test porte sur ces deux recettes ; les autres du catalogue sont ignorées.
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
                })
                .collect::<Vec<_>>()
        };

        // Sans opt-in : seules les recettes vérifiées servent, les autres sont signalées.
        // (Indépendant du statut réel du catalogue, qui évolue avec les preuves.)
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
    }
}
