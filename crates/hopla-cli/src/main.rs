//! HOPLA engine: local build audit and the HCS catalog (see SPEC.md).

mod apply;
mod audit;
mod catalog;
mod check;
mod embedded;
mod evidence;
mod gha;
mod mcp;
mod newproj;
mod ops;
mod premium;
mod recipe;
mod report;
mod wrap;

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
        /// Write the change (otherwise only show the diff)
        #[arg(long)]
        yes: bool,
        /// Run the recipe's verify commands after apply; roll back if one fails
        #[arg(long)]
        verify: bool,
        /// Allow a `tested` recipe whose gain is not proven yet
        #[arg(long)]
        allow_unproven: bool,
        #[arg(long, env = "HOPLA_CATALOG")]
        catalog: Option<PathBuf>,
    },
    /// Create a Cargo project with the catalog's local recipes already applied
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
    /// `cargo build` with the measured settings of applicable recipes, this build only (HCS-070)
    Build {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Also use `tested` recipes whose gain is not proven yet
        #[arg(long, env = "HOPLA_ALLOW_UNPROVEN", value_parser = clap::builder::BoolishValueParser::new())]
        allow_unproven: bool,
        #[arg(long, env = "HOPLA_CATALOG")]
        catalog: Option<PathBuf>,
        /// Passed to `cargo build` as is, e.g. `hopla build --release`
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Measure your own project: clean builds as-is vs `hopla build`, alternating (HCS-071)
    Compare {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Counted clean builds of each variant, after one warm-up each
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..=20))]
        runs: u16,
        /// Also use `tested` recipes whose gain is not proven yet
        #[arg(long, env = "HOPLA_ALLOW_UNPROVEN", value_parser = clap::builder::BoolishValueParser::new())]
        allow_unproven: bool,
        #[arg(long, env = "HOPLA_CATALOG")]
        catalog: Option<PathBuf>,
        /// Passed to `cargo build` as is
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Build times recorded by `hopla build`, per project (local only)
    Stats,
    /// Local MCP server on stdio, for AI assistants (e.g. `claude mcp add hopla -- hopla mcp`)
    Mcp,
    /// What the free CLI does, what premium adds, and where to subscribe
    Upgrade,
    /// Premium catalog: install the signed file you received, check it, or remove it (HCS-080)
    Premium {
        #[command(subcommand)]
        cmd: PremiumCmd,
    },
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
    /// Maintainer: create the premium signing key (secret file, mode 0600); prints the public key
    Keygen { out: PathBuf },
    /// Maintainer: sign this whole catalog into one premium bundle file (HCS-080)
    Pack {
        /// Secret key file from `catalog keygen`
        #[arg(long)]
        key: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
enum PremiumCmd {
    /// Check the bundle's signature, then use it in place of the built-in catalog
    Install { file: PathBuf },
    /// Which catalog is in use
    Status,
    /// Go back to the free built-in catalog
    Remove,
}

fn write_json(path: PathBuf, value: &impl serde::Serialize) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, serde_json::to_string_pretty(value)? + "\n")?;
    eprintln!("wrote {}", path.display());
    Ok(())
}

/// Subscription page, set at release build time (`HOPLA_UPGRADE_URL`).
const UPGRADE_URL: Option<&str> = option_env!("HOPLA_UPGRADE_URL");

fn upgrade_text() -> String {
    let url = UPGRADE_URL.unwrap_or("not open yet: early access on request");
    format!(
        "Free, forever (this binary):
  hopla build / compare / stats / audit / apply / rollback / new / mcp
  the built-in catalog: proven recipes, with their evidence

Premium (in preparation, not priced yet):
  - new recipes as soon as they are proven (they join the free catalog later)
  - catalog re-checked as Rust, crates and CI change
  - you receive one signed file: `hopla premium install <file>`
    (hopla checks the maintainer's signature; nothing is sent from your machine)

Subscribe: {url}
"
    )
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
    let premium = match premium::dir() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e:#}\nUsing the free built-in catalog (`hopla premium status`).");
            None
        }
    };
    let (d, label) = match premium {
        Some((d, created)) => (d, format!("premium of {created}")),
        None => (embedded::dir()?, "built-in".into()),
    };
    let snap = fs::read_dir(d.join("evidence"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| fs::read_to_string(e.path().join("sources.json")).ok())
        .filter_map(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .filter_map(|v| v["checked"].as_str().map(String::from))
        .max()
        .unwrap_or(today);
    eprintln!("catalog: {label}, evidence as of {snap}");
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
                // Without a readable catalog, recipe ids are shown unlabeled.
                let (dir, today) = resolve_catalog(catalog)?;
                let cat = Catalog::load(&dir).ok();
                audit::print_text(&report, |id| match &cat {
                    None => id.to_string(),
                    Some(c) => match c.get(id) {
                        Ok(e) => format!(
                            "{id} ({}; {})\n       next  : hopla apply {id}   (dry run: shows the diff, writes nothing)",
                            format!("{:?}", c.assess(e, &today).status).to_lowercase(),
                            report::best_gain(c, &e.recipe)
                                .map_or("gain not measured yet".into(), |g| format!(
                                    "measured {g}"
                                ))
                        ),
                        Err(_) => format!("{id} (planned, not in catalog)"),
                    },
                });
                eprintln!(
                    "\nEvery day: `hopla build` instead of `cargo build` (measured settings, nothing written) · `hopla audit --report` · `hopla mcp` · `hopla upgrade`"
                );
            }
            return Ok(ExitCode::SUCCESS);
        }
        Cmd::Apply {
            id,
            path,
            yes,
            verify,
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
                    verify,
                    allow_unproven,
                },
            )?;
            return Ok(if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
        Cmd::Build {
            path,
            allow_unproven,
            catalog,
            args,
        } => {
            let (dir, today) = resolve_catalog(catalog)?;
            let cat = Catalog::load(&dir)?;
            return wrap::build(&cat, &today, &path, allow_unproven, &args);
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
            return wrap::compare(&cat, &today, &path, allow_unproven, runs.into(), &args);
        }
        Cmd::Stats => return wrap::stats(),
        Cmd::Mcp => {
            mcp::serve()?;
            return Ok(ExitCode::SUCCESS);
        }
        Cmd::Upgrade => {
            print!("{}", upgrade_text());
            return Ok(ExitCode::SUCCESS);
        }
        Cmd::Premium { cmd } => {
            match cmd {
                PremiumCmd::Install { file } => {
                    let (n, created) = premium::install(&file)?;
                    println!("premium catalog of {created} installed ({n} files, signature ok)");
                }
                PremiumCmd::Status => println!("{}", premium::status()?),
                PremiumCmd::Remove => println!(
                    "{}",
                    if premium::remove()? {
                        "premium catalog removed: free built-in catalog"
                    } else {
                        "no premium catalog installed"
                    }
                ),
            }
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
            }
        }
        CatalogCmd::CheckApply { id, build, write } => {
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
                    // A skipped verify (missing tool) is reported, not a failure of the engine.
                    ok &= pass || f.verify == evidence::VerifyResult::Skipped;
                }
                if write {
                    write_json(cat.evidence_dir(&e.recipe.id).join("roundtrip.json"), &ev)?;
                }
            }
        }
        CatalogCmd::Keygen { out } => {
            let pk = premium::keygen(&out)?;
            eprintln!(
                "secret key written to {} (keep it private, never commit it)",
                out.display()
            );
            println!("{pk}");
            eprintln!("build releases with HOPLA_PREMIUM_PUBKEY={pk}");
        }
        CatalogCmd::Pack { key, out } => {
            let bad = cat.broken.len()
                + cat
                    .entries
                    .iter()
                    .filter(|e| !e.violations.is_empty())
                    .count();
            if bad > 0 {
                bail!("{bad} invalid recipe(s): run `hopla catalog validate`");
            }
            let n = premium::pack(&dir, &key, &today, &out)?;
            eprintln!("signed {n} files into {}", out.display());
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
