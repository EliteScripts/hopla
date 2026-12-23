//! HOPLA engine: local build audit and the HCS catalog (see SPEC.md).

mod appeal;
mod apply;
mod audit;
mod catalog;
mod check;
mod compare;
mod dockerfile;
mod embedded;
mod evidence;
mod gha;
mod mcp;
mod newproj;
mod ops;
mod recipe;
mod report;
mod view;

use anyhow::{Result, bail};
use catalog::Catalog;
use clap::{Parser, Subcommand};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "hopla",
    version,
    about = "Verified build optimizations for Rust, backed by evidence"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Read-only audit of a Cargo project
    Audit {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        json: bool,
        /// Skip measuring the target dir (faster on large projects)
        #[arg(long)]
        no_target_size: bool,
        /// Markdown report: findings plus applicable recipes with their measured gains
        #[arg(long, conflicts_with = "json")]
        report: bool,
        /// Catalog directory (default: the catalog built into this binary)
        #[arg(long, env = "HOPLA_CATALOG")]
        catalog: Option<PathBuf>,
    },
    /// Apply one catalog recipe to a project (dry run unless --yes)
    Apply {
        id: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Write the change, then run the recipe's checks (cargo build, cargo test) and undo it
        /// if one fails (HCS-032). Without --yes: only show the diff
        #[arg(long)]
        yes: bool,
        /// With --yes: skip the recipe's checks
        #[arg(long)]
        no_verify: bool,
        /// Allow a `tested` recipe whose gain is not proven yet
        #[arg(long)]
        allow_unproven: bool,
        #[arg(long, env = "HOPLA_CATALOG")]
        catalog: Option<PathBuf>,
    },
    /// Like cargo new, with the verified recipes already applied (each undone with hopla rollback)
    New {
        name: PathBuf,
        /// Library instead of binary
        #[arg(long)]
        lib: bool,
        /// Also apply `tested` recipes whose gain is not proven yet
        #[arg(long)]
        allow_unproven: bool,
        #[arg(long, env = "HOPLA_CATALOG")]
        catalog: Option<PathBuf>,
    },
    /// Measure your own project: clean builds as-is vs with the recipes that apply, alternating.
    /// Writes nothing to the project (HCS-071)
    Compare {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Counted clean builds of each variant, after one warm-up each
        #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u16).range(1..=20))]
        runs: u16,
        /// Also use `tested` recipes whose gain is not proven yet
        #[arg(long)]
        allow_unproven: bool,
        #[arg(long, env = "HOPLA_CATALOG")]
        catalog: Option<PathBuf>,
        /// Passed to `cargo build` as is
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// List the Cargo projects under a folder with what each has to do, then audit the one you pick
    Projects {
        /// Folder that holds your projects, searched 4 levels deep
        #[arg(default_value = ".", env = "HOPLA_PROJECTS")]
        dir: PathBuf,
        #[arg(long, env = "HOPLA_CATALOG")]
        catalog: Option<PathBuf>,
    },
    /// Local MCP server on stdio, for AI assistants (once for all projects: `claude mcp add -s user hopla -- hopla mcp`)
    Mcp,
    /// Restore the files a recipe changed, byte for byte
    Rollback {
        id: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Restore even if the files were edited after apply
        #[arg(long)]
        force: bool,
    },
    /// Catalog operations (HCS v1)
    Catalog {
        /// Catalog directory (default: ./catalog inside the HOPLA repo, else the built-in catalog)
        #[arg(long, env = "HOPLA_CATALOG")]
        dir: Option<PathBuf>,
        #[command(subcommand)]
        cmd: CatalogCmd,
    },
}

#[derive(Subcommand)]
enum CatalogCmd {
    /// Static validation (HCS-001..040)
    Validate,
    /// Computed status of every recipe, with blockers
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Write index.json, or check it is current (HCS-061)
    Index {
        #[arg(long)]
        check: bool,
    },
    /// Search recipes by words
    Search {
        #[arg(default_value = "")]
        query: String,
    },
    /// Print a recipe
    Get { id: String },
    /// Gate HCS-011: check every source quote on the live official page
    CheckSources {
        id: Option<String>,
        /// Store evidence in catalog/evidence/<id>/sources.json
        #[arg(long)]
        write: bool,
    },
    /// Gate HCS-023/030: detect, apply, idempotence, byte-identical rollback on fixtures
    CheckApply {
        id: Option<String>,
        /// Also run verify commands (cargo build/test) after apply
        #[arg(long)]
        build: bool,
        #[arg(long)]
        write: bool,
    },
    /// List source URLs
    Urls,
}

fn write_json(path: PathBuf, value: &impl serde::Serialize) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, serde_json::to_string_pretty(value)? + "\n")?;
    eprintln!("wrote {}", path.display());
    Ok(())
}

/// HCS-053: check every appeal of `catalog/appeals/<id>/` against its review, SPEC.md and the live pages.
fn check_appeals(
    cat: &catalog::Catalog,
    e: &catalog::Entry,
    write: bool,
    cache: &mut BTreeMap<String, Result<String, String>>,
) -> Result<bool> {
    let dir = cat.root.join("appeals").join(&e.recipe.id);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Ok(true);
    };
    let mut paths: Vec<PathBuf> = rd
        .filter_map(|x| x.ok().map(|x| x.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    paths.sort();
    let spec = cat
        .root
        .parent()
        .and_then(|p| fs::read_to_string(p.join("SPEC.md")).ok());
    let mut ok = true;
    for p in paths {
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        let id = &e.recipe.id;
        let review_path = cat
            .evidence_dir(id)
            .join("reviews")
            .join(format!("{stem}.json"));
        let fail = |why: String| println!("{id:<30} INVALID appeal {stem}: HCS-053: {why}");
        let Ok(review_bytes) = fs::read(&review_path) else {
            fail(format!("no review {}", review_path.display()));
            ok = false;
            continue;
        };
        let review: evidence::Review = match serde_json::from_slice(&review_bytes) {
            Ok(r) => r,
            Err(x) => {
                fail(format!("{}: {x}", review_path.display()));
                ok = false;
                continue;
            }
        };
        let appeal: appeal::Appeal = match toml::from_str(&fs::read_to_string(&p)?) {
            Ok(a) => a,
            Err(x) => {
                fail(x.to_string());
                ok = false;
                continue;
            }
        };
        let review_sha = catalog::sha256(&review_bytes);
        let mut errors = appeal::validate(&appeal, review.findings.len(), &cat.official);
        if appeal.review_sha256 != review_sha {
            errors.push("review_sha256 does not match the review file".into());
        }
        if review.recipe_sha256 != e.sha256 {
            errors.push("the review is for another recipe version".into());
        }
        if !review.reviewer.starts_with("model:") {
            errors.push("only a model review can be appealed".into());
        }
        if !errors.is_empty() {
            fail(errors.join("; "));
            ok = false;
            continue;
        }
        let mut fetch = |u: &str| check::fetch(u).map_err(|x| x.to_string());
        let ev = appeal::check(&appeal, &e.sha256, spec.as_deref(), &mut fetch, cache);
        for r in &ev.results {
            println!(
                "{id:<30} {} appeal {stem} #{} {}",
                if r.found { "found  " } else { "MISSING" },
                r.finding,
                r.source
            );
            ok &= r.found;
        }
        for f in appeal::unrefuted(&appeal, review.findings.len()) {
            println!("{id:<30} MISSING appeal {stem} #{f} (no refutation)");
            ok = false;
        }
        if write {
            write_json(
                cat.evidence_dir(id)
                    .join("appeals")
                    .join(format!("{stem}.json")),
                &ev,
            )?;
        }
    }
    Ok(ok)
}

/// Explicit dir; else ./catalog when run inside the HOPLA repo; else the built-in catalog.
/// Returns the dir and the date evidence is judged at: today for a live catalog, the snapshot date
/// for the built-in one (its evidence cannot be refreshed by the user).
fn resolve_catalog(dir: Option<PathBuf>) -> Result<(PathBuf, String)> {
    let today = evidence::today();
    if let Some(d) = dir {
        return Ok((d, today));
    }
    if std::path::Path::new("SPEC.md").is_file()
        && std::path::Path::new("catalog/official-sources.toml").is_file()
    {
        return Ok((PathBuf::from("catalog"), today));
    }
    let d = embedded::dir()?;
    let snap = fs::read_dir(d.join("evidence"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| fs::read_to_string(e.path().join("sources.json")).ok())
        .filter_map(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .filter_map(|v| v["checked"].as_str().map(String::from))
        .max()
        .unwrap_or(today);
    eprintln!("catalog: built-in, evidence as of {snap}");
    Ok((d, snap))
}

fn run() -> Result<ExitCode> {
    let (dir, cmd) = match Cli::parse().cmd {
        Cmd::Audit {
            path,
            json,
            no_target_size,
            report: md,
            catalog,
        } => {
            let report = audit::run(&path, !no_target_size)?;
            if md {
                let (dir, today) = resolve_catalog(catalog)?;
                let cat = Catalog::load(&dir)?;
                let apps = report::applicable(&cat, &path, &today)?;
                print!(
                    "{}",
                    report::markdown(&report, &apps, &format!("evidence as of {today}"))
                );
            } else if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                // Without a readable catalog, findings are shown without recipes.
                let (dir, today) = resolve_catalog(catalog)?;
                let cat = Catalog::load(&dir).ok();
                view::audit(&report, cat.as_ref(), &path, &today)?;
            }
            return Ok(ExitCode::SUCCESS);
        }
        Cmd::Apply {
            id,
            path,
            yes,
            no_verify,
            allow_unproven,
            catalog,
        } => {
            let (dir, today) = resolve_catalog(catalog)?;
            let cat = Catalog::load(&dir)?;
            let ok = apply::apply(
                &cat,
                &today,
                &id,
                &path,
                apply::Opts {
                    yes,
                    verify: yes && !no_verify,
                    allow_unproven,
                },
            )?;
            return Ok(if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
        Cmd::Compare {
            path,
            runs,
            allow_unproven,
            catalog,
            args,
        } => {
            let (dir, today) = resolve_catalog(catalog)?;
            let cat = Catalog::load(&dir)?;
            return compare::compare(&cat, &today, &path, allow_unproven, runs.into(), &args);
        }
        Cmd::Projects { dir, catalog } => {
            let (cdir, today) = resolve_catalog(catalog)?;
            view::projects(&dir, &Catalog::load(&cdir)?, &today)?;
            return Ok(ExitCode::SUCCESS);
        }
        Cmd::Mcp => {
            mcp::serve()?;
            return Ok(ExitCode::SUCCESS);
        }
        Cmd::New {
            name,
            lib,
            allow_unproven,
            catalog,
        } => {
            let (dir, today) = resolve_catalog(catalog)?;
            let cat = Catalog::load(&dir)?;
            return newproj::create(&cat, &today, &name, lib, allow_unproven);
        }
        Cmd::Rollback { id, path, force } => {
            apply::rollback(&path, &id, force)?;
            return Ok(ExitCode::SUCCESS);
        }
        Cmd::Catalog { dir, cmd } => (dir, cmd),
    };
    let (dir, today) = resolve_catalog(dir)?;
    let cat = Catalog::load(&dir)?;
    let select = |id: &Option<String>| -> Result<Vec<&catalog::Entry>> {
        Ok(match id {
            Some(id) => vec![cat.get(id)?],
            None => cat.entries.iter().collect(),
        })
    };
    let mut ok = true;
    match cmd {
        CatalogCmd::Validate => {
            for (p, v) in &cat.broken {
                eprintln!("{}: {v}", p.display());
            }
            for e in &cat.entries {
                for v in &e.violations {
                    eprintln!("{}: {v}", e.path.display());
                }
            }
            let bad = cat.broken.len()
                + cat
                    .entries
                    .iter()
                    .filter(|e| !e.violations.is_empty())
                    .count();
            println!(
                "{} valid, {bad} invalid",
                cat.entries.len() + cat.broken.len() - bad
            );
            ok = bad == 0;
        }
        CatalogCmd::Status { json } => {
            let rows: Vec<_> = cat
                .entries
                .iter()
                .map(|e| (e, cat.assess(e, &today)))
                .collect();
            if json {
                let v: Vec<_> = rows.iter().map(|(e, a)| serde_json::json!({"id": e.recipe.id, "status": a.status, "blockers": a.blockers})).collect();
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for (e, a) in &rows {
                    println!(
                        "{:<30} {:<10} {}",
                        e.recipe.id,
                        format!("{:?}", a.status).to_lowercase(),
                        a.blockers
                            .first()
                            .map(|b| b.to_string())
                            .unwrap_or_default()
                    );
                    for b in a.blockers.iter().skip(1) {
                        println!("{:<41} {b}", "");
                    }
                }
            }
            ok = cat.broken.is_empty()
                && rows
                    .iter()
                    .all(|(_, a)| a.status != evidence::Status::Invalid);
        }
        CatalogCmd::Index { check } => {
            let json = cat.index_json()?;
            let path = dir.join("index.json");
            if check {
                if fs::read_to_string(&path).ok().as_deref() != Some(json.as_str()) {
                    bail!(
                        "HCS-061: {} is stale, run `hopla catalog index`",
                        path.display()
                    );
                }
                println!("index current ({} recipes)", cat.entries.len());
            } else {
                fs::write(&path, json)?;
                println!("wrote {}", path.display());
            }
        }
        CatalogCmd::Search { query } => {
            for e in cat.search(&query) {
                println!(
                    "{:<30} {:<10} {}",
                    e.recipe.id,
                    format!("{:?}", cat.assess(e, &today).status).to_lowercase(),
                    e.recipe.title
                );
            }
        }
        CatalogCmd::Get { id } => print!("{}", fs::read_to_string(&cat.get(&id)?.path)?),
        CatalogCmd::CheckSources { id, write } => {
            let mut cache = BTreeMap::new();
            for e in select(&id)? {
                let ev = check::check_sources(&e.recipe, &e.sha256, &mut cache);
                for r in &ev.results {
                    println!(
                        "{:<30} {} {}",
                        e.recipe.id,
                        if r.found { "found  " } else { "MISSING" },
                        r.url
                    );
                    ok &= r.found;
                }
                if write {
                    write_json(cat.evidence_dir(&e.recipe.id).join("sources.json"), &ev)?;
                }
                ok &= check_appeals(&cat, e, write, &mut cache)?;
            }
        }
        CatalogCmd::CheckApply { id, build, write } => {
            // HCS-006: each system writes its own roundtrip evidence.
            let os = std::env::consts::OS;
            if write && !recipe::SYSTEMS.contains(&os) {
                bail!("no roundtrip evidence is kept for {os} (HCS-006)");
            }
            let fixtures = dir.join("fixtures");
            for e in select(&id)? {
                if !e.violations.is_empty() {
                    println!("{:<30} skipped: invalid recipe", e.recipe.id);
                    ok = false;
                    continue;
                }
                let ev = check::roundtrip(&e.recipe, &e.sha256, &fixtures, build)?;
                for f in &ev.fixtures {
                    let pass = !f.detected
                        || (f.apply_clears_detect
                            && f.idempotent
                            && f.rollback_identical
                            && (!build || f.verify == evidence::VerifyResult::Pass));
                    println!(
                        "{:<30} {:<18} detected={} clears={} idempotent={} rollback={} verify={:?}",
                        e.recipe.id,
                        f.fixture,
                        f.detected,
                        f.apply_clears_detect,
                        f.idempotent,
                        f.rollback_identical,
                        f.verify
                    );
                    // A skipped verify (missing tool) is reported, not a failure of the engine;
                    // nor is a failure on a system the recipe does not list (HCS-006): that is
                    // the evidence keeping it off this system.
                    let listed = e.recipe.applies.os.iter().any(|o| o == os);
                    ok &= pass || f.verify == evidence::VerifyResult::Skipped || !listed;
                }
                if write {
                    let file = evidence::roundtrip_file(std::env::consts::OS);
                    write_json(cat.evidence_dir(&e.recipe.id).join(file), &ev)?;
                }
            }
        }
        CatalogCmd::Urls => {
            let urls: std::collections::BTreeSet<&str> = cat
                .entries
                .iter()
                .flat_map(|e| e.recipe.source.iter().map(|s| s.url.as_str()))
                .collect();
            urls.iter().for_each(|u| println!("{u}"));
        }
    }
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
