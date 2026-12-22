//! `hopla new`: `cargo new`, then every applicable local recipe, through the normal apply path
//! (status gate, backup, rollback). Nothing a user could not undo with `hopla rollback`.

use crate::apply::{self, Opts};
use crate::catalog::Catalog;
use crate::evidence::Status;
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::{Command, ExitCode};

pub fn create(
    cat: &Catalog,
    today: &str,
    name: &Path,
    lib: bool,
    allow_unproven: bool,
) -> Result<ExitCode> {
    if name.exists() {
        bail!(
            "{} already exists: run `hopla audit` on it instead",
            name.display()
        );
    }
    let ok = Command::new("cargo")
        .arg("new")
        .args(lib.then_some("--lib"))
        .arg("--")
        .arg(name)
        .status()
        .context("`cargo` is needed")?;
    if !ok.success() {
        bail!("cargo new failed");
    }
    let mut applied = Vec::new();
    let rustc = crate::recipe::project_rustc(name);
    for e in &cat.entries {
        let r = &e.recipe;
        let status = cat.assess(e, today).status;
        let allowed = status == Status::Verified || (allow_unproven && status == Status::Tested);
        let tools_ok = r.requires.iter().all(|t| crate::check::in_path(t));
        let offered = r.not_offered(std::env::consts::OS, rustc).is_none(); // HCS-006/007
        let blocked = cat.block(e, today).is_some(); // HCS-052
        if r.applies.tool != "cargo" || !allowed || !tools_ok || !offered || blocked {
            continue;
        }
        let env = |k: &str| std::env::var(k).ok();
        if !crate::ops::detect(name, &r.detect, &env)? {
            continue;
        }
        println!("\n== {} ({})", r.id, r.title);
        let opts = Opts {
            yes: true,
            verify: false,
            allow_unproven,
        };
        if apply::apply(cat, today, &r.id, name, opts)? {
            applied.push(r.id.clone());
        }
    }
    println!(
        "\nCreated {} with {} recipe(s): {}",
        name.display(),
        applied.len(),
        if applied.is_empty() {
            "none (no verified recipe applies; try --allow-unproven)".into()
        } else {
            applied.join(", ")
        }
    );
    println!(
        "Undo any of them: hopla rollback <recipe> --path {}",
        name.display()
    );
    Ok(ExitCode::SUCCESS)
}
