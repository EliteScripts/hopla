//! `hopla apply` / `hopla rollback` on a user project (HCS-023 outside fixtures).
//! Dry run by default. The backup is written BEFORE any project file changes, and rollback refuses
//! to overwrite edits made after the apply.

use crate::catalog::{Catalog, Entry, sha256};
use crate::evidence::Status;
use crate::{check, gha, ops};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const BACKUPS: &str = ".hopla/backups";
/// `.hopla/.gitignore`: the directory ignores itself, so the project's .gitignore is never edited.
const SELF_IGNORE: &str = "*\n";

#[derive(Serialize, Deserialize)]
struct Saved {
    recipe: String,
    recipe_sha256: String,
    date: String,
    /// Original text of each touched file; `None` = the file did not exist.
    before: BTreeMap<String, Option<String>>,
    /// sha256 of each file right after apply; `None` = absent.
    after: BTreeMap<String, Option<String>>,
}

fn backup_path(root: &Path, id: &str) -> PathBuf {
    root.join(BACKUPS).join(format!("{id}.json"))
}

fn digest(path: &Path) -> Result<Option<String>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(sha256(&b))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

/// Files the recipe may touch, relative to the project root.
fn touched(root: &Path, e: &Entry) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for op in &e.recipe.apply {
        if op.is_workflow() {
            if let Ok(rd) = fs::read_dir(root.join(gha::WORKFLOWS)) {
                for f in rd.flatten() {
                    let n = f.file_name().to_string_lossy().into_owned();
                    if n.ends_with(".yml") || n.ends_with(".yaml") {
                        out.push(format!("{}/{n}", gha::WORKFLOWS));
                    }
                }
            }
        } else {
            out.push(op.file.clone());
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Unified diff of what apply would change, computed on a private copy.
fn preview(root: &Path, e: &Entry) -> Result<(String, ops::Backup)> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("hopla-preview-{}-{nanos}", std::process::id()));
    // create_dir, not create_dir_all: fails on a pre-existing path or symlink instead of following it.
    fs::create_dir(&tmp).with_context(|| format!("create {}", tmp.display()))?;
    let (a, b) = (tmp.join("a"), tmp.join("b"));
    for f in touched(root, e)? {
        let src = root.join(&f);
        if src.is_file() {
            for d in [&a, &b] {
                fs::create_dir_all(d.join(&f).parent().unwrap())?;
                fs::copy(&src, d.join(&f))?;
            }
        }
    }
    let backup = ops::apply_recipe(&b, &e.recipe)?;
    let out = Command::new("diff")
        .args(["-ruN", "a", "b"])
        .current_dir(&tmp)
        .output()
        .context("`diff` is needed to show the change")?;
    let _ = fs::remove_dir_all(&tmp);
    Ok((String::from_utf8_lossy(&out.stdout).into_owned(), backup))
}

fn status_ok(status: Status, allow_unproven: bool) -> Result<()> {
    match status {
        Status::Verified => Ok(()),
        Status::Tested if allow_unproven => {
            eprintln!("warning: recipe is `tested`, not `verified`: the gain is not proven");
            Ok(())
        }
        Status::Tested => bail!(
            "recipe is `tested`, not `verified`: rerun with --allow-unproven to try it anyway"
        ),
        s => bail!(
            "recipe is `{}`: only tested or verified recipes can be applied",
            format!("{s:?}").to_lowercase()
        ),
    }
}

/// Removes, on drop, a file that did not exist when the guard was made: covers every exit path.
struct RemoveIfNew(Option<PathBuf>);

impl RemoveIfNew {
    fn new(path: PathBuf) -> Self {
        Self(fs::symlink_metadata(&path).is_err().then_some(path))
    }
}

impl Drop for RemoveIfNew {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = fs::remove_file(p);
        }
    }
}

/// Runs one check line in `root`; true if it passes.
fn run_line(root: &Path, line: &str) -> Result<bool> {
    let mut parts = line.split_whitespace();
    let Some(prog) = parts.next() else {
        return Ok(true);
    };
    Ok(Command::new(prog)
        .args(parts)
        .current_dir(root)
        .status()
        .with_context(|| format!("run `{line}`"))?
        .success())
}

/// The recipe's checks (HCS-032); the first that fails, if any.
fn run_verify(root: &Path, e: &Entry) -> Result<Option<String>> {
    // `root` is the workspace root (HCS-029), where Cargo writes the lock file. A Cargo.lock the
    // check creates in a project that had none is not part of the recipe's change (HCS-032).
    let _lock = RemoveIfNew::new(root.join("Cargo.lock"));
    for line in &e.recipe.verify.run {
        eprintln!("verify: {line}");
        if !run_line(root, line)? {
            return Ok(Some(line.clone()));
        }
    }
    Ok(None)
}

/// After a failed check and the rollback: the same check on the files as they were tells a
/// failure the recipe causes from one the project already had (HCS-032).
fn diagnose(root: &Path, id: &str, line: &str) -> Result<()> {
    eprintln!("verify failed: `{line}`. Running it again without the recipe, to find the cause.");
    let _lock = RemoveIfNew::new(root.join("Cargo.lock"));
    if run_line(root, line)? {
        println!(
            "rolled back: `{line}` passes without the recipe and fails with it, so `{id}` breaks it on this project."
        );
    } else {
        println!(
            "rolled back: `{line}` also fails without the recipe, so `{id}` is not the cause. If dependencies are not downloaded yet, run `cargo fetch`, then apply again. Otherwise fix the failing build or test first: --no-verify would apply the recipe unchecked."
        );
    }
    Ok(())
}

pub struct Opts {
    pub yes: bool,
    pub verify: bool,
    pub allow_unproven: bool,
}

pub fn apply(cat: &Catalog, today: &str, id: &str, root: &Path, o: Opts) -> Result<bool> {
    let root = ops::project_root(root)?;
    let e = cat.get(id)?;
    let m = crate::recipe::manifests(&e.recipe.applies.tool);
    if !m.iter().any(|f| root.join(f).is_file()) {
        bail!(
            "{} has no {}: not a project for `{id}`",
            root.display(),
            m.join(" or ")
        );
    }
    let rustc = crate::recipe::project_rustc(&root);
    if let Some(why) = e.recipe.not_offered(std::env::consts::OS, rustc) {
        bail!("{why}. Nothing written");
    }
    // HCS-052: a review found a defect. --allow-unproven accepts an unproven gain, not that.
    let block = cat.block(e, today);
    if o.yes
        && let Some(b) = &block
    {
        bail!(
            "`{id}` is not applied: {} (HCS-052). `hopla catalog status` shows every block. Nothing written",
            b.msg
        );
    }
    // A dry run writes nothing: it is allowed on a `tested` recipe, the gate applies to --yes.
    let status = cat.assess(e, today).status;
    status_ok(status, o.allow_unproven || !o.yes)?;
    let bp = backup_path(&root, id);
    if bp.exists() {
        bail!(
            "`{id}` is already applied ({}): run `hopla rollback {id}` first",
            bp.display()
        );
    }
    let env = |k: &str| std::env::var(k).ok();
    if !ops::detect(&root, &e.recipe.detect, &env)? {
        println!("nothing to do: `{id}` does not apply to this project");
        return Ok(true);
    }
    let (diff, _) = preview(&root, e)?;
    print!("{diff}");
    // HCS-008: what the change costs besides build time, before anything is written.
    for t in &e.recipe.tradeoffs {
        println!("cost: {}", t.text());
    }
    // HCS-031: a missing required tool could break every build (a compiler wrapper that does
    // not exist) and the change could not be checked: refuse before writing anything.
    let missing: Vec<&str> = e
        .recipe
        .requires
        .iter()
        .filter(|t| !check::in_path(t))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        let tools = missing.join(", ");
        if o.yes {
            bail!(
                "`{id}` needs {tools}, which is not installed: install it, then rerun. Nothing written (HCS-031)"
            );
        }
        println!("note: `{id}` needs {tools}, which is not installed: --yes refuses until it is.");
    }
    if let Some(b) = &block {
        println!("note: `{id}` is {}: --yes refuses it (HCS-052).", b.msg);
        println!("dry run: nothing written.");
        return Ok(true);
    }
    if !o.yes {
        let flag = if status == Status::Tested && !o.allow_unproven {
            " --allow-unproven"
        } else {
            ""
        };
        println!("dry run: nothing written. Rerun with --yes{flag} to apply.");
        return Ok(true);
    }
    // 1. Backup on disk first.
    let mut before = BTreeMap::new();
    for f in touched(&root, e)? {
        let p = root.join(&f);
        let text = match fs::read(&p) {
            Ok(b) => Some(
                String::from_utf8(b)
                    .with_context(|| format!("{f} is not UTF-8: refusing to edit"))?,
            ),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(err).with_context(|| format!("read {f}")),
        };
        before.insert(f, text);
    }
    let mut saved = Saved {
        recipe: id.into(),
        recipe_sha256: e.sha256.clone(),
        date: today.into(),
        before,
        after: BTreeMap::new(),
    };
    ops::refuse_links_below(&root, &bp)?;
    fs::create_dir_all(bp.parent().unwrap())?;
    let gi = root.join(".hopla/.gitignore");
    if !gi.exists() {
        ops::write_in(&root, &gi, SELF_IGNORE)?;
    }
    ops::write_in(&root, &bp, serde_json::to_string_pretty(&saved)?)?;
    // 2. Apply (the engine rolls back by itself if a write fails).
    if let Err(err) = ops::apply_recipe(&root, &e.recipe) {
        fs::remove_file(&bp)?;
        return Err(err);
    }
    for f in saved.before.keys() {
        saved.after.insert(f.clone(), digest(&root.join(f))?);
    }
    ops::write_in(&root, &bp, serde_json::to_string_pretty(&saved)?)?;
    println!("applied `{id}`. Undo: hopla rollback {id}");
    // 3. Verify; on failure, undo.
    if o.verify
        && let Some(line) = run_verify(&root, e)?
    {
        rollback(&root, id, false)?;
        diagnose(&root, id, &line)?;
        return Ok(false);
    }
    Ok(true)
}

pub fn rollback(root: &Path, id: &str, force: bool) -> Result<()> {
    let here = root
        .canonicalize()
        .with_context(|| format!("path not found: {}", root.display()))?;
    let ws = ops::project_root(&here)?;
    // A backup written in a member directory by hopla 0.1.0/0.1.1 is restored where it was made.
    let root = if !backup_path(&ws, id).exists() && backup_path(&here, id).exists() {
        here
    } else {
        ws
    };
    let bp = backup_path(&root, id);
    let saved: Saved =
        serde_json::from_str(&fs::read_to_string(&bp).with_context(|| {
            format!("no backup for `{id}` in {}", root.join(BACKUPS).display())
        })?)?;
    if saved.after.is_empty() && !force {
        bail!(
            "apply of `{id}` did not finish; inspect the files, then rerun with --force to restore the originals"
        );
    }
    for (f, h) in &saved.after {
        if &digest(&root.join(f))? != h && !force {
            bail!(
                "{f} changed after apply: rollback would lose those edits. Rerun with --force to restore the original anyway"
            );
        }
    }
    for (f, text) in &saved.before {
        let p = root.join(f);
        match text {
            Some(t) => ops::write_in(&root, &p, t)?,
            None => {
                let _ = fs::remove_file(&p);
                if let Some(d) = p.parent().filter(|d| *d != root) {
                    let _ = fs::remove_dir(d); // only if empty
                }
            }
        }
    }
    fs::remove_file(&bp)?;
    let _ = fs::remove_dir(root.join(BACKUPS)); // only if empty
    let dot = root.join(".hopla");
    let only_ours = fs::read_dir(&dot).is_ok_and(|d| d.count() == 1)
        && fs::read_to_string(dot.join(".gitignore")).is_ok_and(|s| s == SELF_IGNORE);
    if only_ours {
        let _ = fs::remove_file(dot.join(".gitignore"));
    }
    let _ = fs::remove_dir(dot); // only if empty
    println!("rolled back `{id}`");
    Ok(())
}
