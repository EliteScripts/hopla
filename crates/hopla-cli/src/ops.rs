//! Declarative detect/apply on TOML files, with an engine-owned byte backup (HCS-021..023).
//! Uses toml_edit so untouched formatting and comments are preserved.

use crate::recipe::{Cond, Op, Recipe, key_path};
use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table};

fn load(path: &Path) -> Result<DocumentMut> {
    if !path.exists() {
        return Ok(DocumentMut::new());
    }
    let s = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    s.parse::<DocumentMut>()
        .with_context(|| format!("parse {}", path.display()))
}

/// The directory hopla reads and writes for `path`: its Cargo workspace root (HCS-029), where Cargo
/// reads profiles (it ignores them in a member's Cargo.toml) and where `.cargo/config.toml` covers
/// every member. `path` itself when it has no Cargo.toml (never a guess from a parent directory),
/// or when Cargo cannot tell. Says so when it moves.
pub fn project_root(path: &Path) -> Result<PathBuf> {
    let dir = path
        .canonicalize()
        .with_context(|| format!("path not found: {}", path.display()))?;
    if !dir.join("Cargo.toml").is_file() {
        return Ok(dir);
    }
    let found = std::process::Command::new("cargo")
        .args(["locate-project", "--workspace", "--message-format", "plain"])
        .current_dir(&dir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|m| Path::new(m.trim()).parent()?.canonicalize().ok());
    match found {
        Some(root) if root != dir => {
            eprintln!(
                "hopla: working at the workspace root {} (HCS-029): Cargo reads profiles there",
                root.display()
            );
            Ok(root)
        }
        _ => Ok(dir),
    }
}

/// Writes `bytes` to `path` so that a crash leaves the old or the new content, never a mix (HCS-028):
/// a sibling temporary file, flushed to disk, then renamed over the target, with the target's
/// permissions. Refuses to replace a symbolic link; the rename itself never follows one.
pub fn write_atomic(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!(
            "HCS-028: {} is a symbolic link; hopla does not write through links",
            path.display()
        );
    }
    let name = path
        .file_name()
        .with_context(|| format!("HCS-028: no file name in {}", path.display()))?;
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!(
            "HCS-028: {} is a symbolic link; hopla does not write through links",
            dir.display()
        );
    }
    let tmp = dir.join(format!(".{}.hopla-tmp", name.to_string_lossy()));
    // A temporary file left by a crash goes first; `create_new` then never follows a planted link.
    let _ = fs::remove_file(&tmp);
    if let Err(err) = write_tmp_then_rename(&tmp, path, bytes.as_ref()) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("write {}", path.display()));
    }
    // Makes the rename itself durable.
    #[cfg(unix)]
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// HCS-028: writes a project file only if no directory between `root` and it is a link (`.cargo`,
/// `.github`, `.hopla` pointing elsewhere would move the write out of the project). Links above the
/// root are the user's own layout (`/var` on macOS, a linked home or disk) and are fine.
pub fn write_in(root: &Path, path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    refuse_links_below(root, path)?;
    write_atomic(path, bytes)
}

/// HCS-028: refuses before creating any directory when one between `root` and `path` is a link.
pub fn refuse_links_below(root: &Path, path: &Path) -> Result<()> {
    for a in path.ancestors().skip(1) {
        if a == root || !a.starts_with(root) {
            break;
        }
        if fs::symlink_metadata(a).is_ok_and(|m| m.file_type().is_symlink()) {
            bail!(
                "HCS-028: {} is a symbolic link; hopla does not write through links",
                a.display()
            );
        }
    }
    Ok(())
}

fn write_tmp_then_rename(tmp: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)?;
    f.write_all(bytes)?;
    if let Ok(m) = fs::metadata(path) {
        f.set_permissions(m.permissions())?;
    }
    f.sync_all()?;
    fs::rename(tmp, path)
}

fn has_key(doc: &DocumentMut, key: &str) -> bool {
    let Some(parts) = key_path(key) else {
        return false;
    };
    let mut item: &Item = doc.as_item();
    for p in parts {
        match item.as_table_like().and_then(|t| t.get(p)) {
            Some(next) => item = next,
            None => return false,
        }
    }
    !item.is_none()
}

/// Env conditions are evaluated against `env` (the caller decides: real env, or a clean one for fixtures).
/// The variables that set a Cargo config key (HCS-020 `cargo_unset`): `CARGO_<KEY>`, plus Cargo's
/// short names for the two wrappers. A key under `package.*` has none.
pub fn cargo_env_names(key: &str) -> Vec<String> {
    let mut v = Vec::new();
    if !key.contains('*') {
        v.push(format!(
            "CARGO_{}",
            key.to_uppercase().replace(['.', '-'], "_")
        ));
    }
    match key {
        "build.rustc-wrapper" => v.push("RUSTC_WRAPPER".into()),
        "build.rustc-workspace-wrapper" => v.push("RUSTC_WORKSPACE_WRAPPER".into()),
        _ => {}
    }
    v
}

/// The variables naming the user's home, in order: `USERPROFILE` comes first on Windows.
const HOME_VARS: &[&str] = if cfg!(windows) {
    &["USERPROFILE", "HOME"]
} else {
    &["HOME"]
};

/// The user's home directory, from the first non-empty of `HOME_VARS`.
pub fn home() -> Option<PathBuf> {
    HOME_VARS
        .iter()
        .find_map(|n| std::env::var_os(n).filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

/// HCS-020 `cargo_unset`: the key is set by none of the config files Cargo reads for this project
/// (`.cargo/config.toml` or `.cargo/config` in the project dir and every parent, then `$CARGO_HOME`)
/// and by none of its variables. Otherwise a recipe writing it to Cargo.toml would change nothing.
fn cargo_unset(root: &Path, key: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<bool> {
    if cargo_env_names(key)
        .iter()
        .any(|n| env(n).is_some_and(|v| !v.is_empty()))
    {
        return Ok(false);
    }
    let home = env("CARGO_HOME").map(PathBuf::from).or_else(|| {
        let h = HOME_VARS
            .iter()
            .find_map(|n| env(n).filter(|v| !v.is_empty()));
        h.map(|h| PathBuf::from(h).join(".cargo"))
    });
    let dirs = root.ancestors().map(|d| d.join(".cargo")).chain(home);
    for d in dirs {
        for name in ["config.toml", "config"] {
            let p = d.join(name);
            if p.is_file() && has_key(&load(&p)?, key) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub fn detect(root: &Path, conds: &[Cond], env: &dyn Fn(&str) -> Option<String>) -> Result<bool> {
    for c in conds {
        let ok = if let Some(var) = &c.env_unset {
            env(var).is_none_or(|v| v.is_empty())
        } else if let Some(k) = &c.cargo_unset {
            cargo_unset(root, k, env)?
        } else if let Some(action) = &c.workflow_missing {
            workflows(root)?
                .iter()
                .any(|(name, text)| crate::gha::missing(name, text, action))
        } else if let Some(a) = &c.workflow_without {
            !workflows(root)?
                .iter()
                .any(|(_, text)| crate::gha::uses_anywhere(text, a))
        } else if c.dockerfile_chef.is_some() {
            crate::dockerfile::eligible(root)
        } else if let Some(t) = &c.workflow_cargo_install {
            workflows(root)?
                .iter()
                .any(|(name, text)| crate::gha::install_missing(name, text, t))
        } else if let Some(k) = &c.workflow_env_missing {
            workflows(root)?
                .iter()
                .any(|(name, text)| crate::gha::env_missing(name, text, k))
        } else if let Some(w) = &c.workflow_input_missing {
            workflows(root)?
                .iter()
                .any(|(name, text)| crate::gha::input_missing(name, text, &w.uses, &w.key))
        } else if let Some(paths) = &c.exists_any {
            // Regular files only: a symlink is not followed out of the project.
            paths
                .iter()
                .any(|p| fs::symlink_metadata(root.join(p)).is_ok_and(|m| m.is_file()))
        } else {
            let file = c.file.as_deref().context("condition without file")?;
            let doc = load(&root.join(file))?;
            match (&c.missing, &c.present) {
                (Some(k), None) => !has_key(&doc, k),
                (None, Some(k)) => has_key(&doc, k),
                _ => bail!("invalid condition"),
            }
        };
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

fn to_edit(v: &toml::Value) -> Result<Item> {
    Ok(match v {
        toml::Value::String(s) => toml_edit::value(s.as_str()),
        toml::Value::Integer(i) => toml_edit::value(*i),
        toml::Value::Float(f) => toml_edit::value(*f),
        toml::Value::Boolean(b) => toml_edit::value(*b),
        _ => bail!("HCS-021: only scalar values"),
    })
}

fn set_key(doc: &mut DocumentMut, key: &str, val: Item) -> Result<()> {
    let parts = key_path(key).with_context(|| format!("HCS-022: invalid key `{key}`"))?;
    let (last, parents) = parts.split_last().context("empty key")?;
    let mut table: &mut Table = doc.as_table_mut();
    let depth = parents.len();
    for (i, p) in parents.iter().enumerate() {
        let entry = table.entry(p).or_insert_with(|| {
            let mut t = Table::new();
            // Intermediate tables stay implicit: `[profile.dev]` rather than `[profile]` + `[profile.dev]`.
            t.set_implicit(i + 1 < depth);
            Item::Table(t)
        });
        table = entry
            .as_table_mut()
            .with_context(|| format!("`{p}` in `{key}` is not a table"))?;
    }
    table.insert(last, val);
    Ok(())
}

/// `(file name, text)` of every `.github/workflows/*.yml|yaml`, sorted by name.
fn workflows(root: &Path) -> Result<Vec<(String, String)>> {
    let dir = root.join(crate::gha::WORKFLOWS);
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries {
            let path = e?.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            if path.is_file() && (name.ends_with(".yml") || name.ends_with(".yaml")) {
                out.push((
                    name,
                    fs::read_to_string(&path)
                        .with_context(|| format!("read {}", path.display()))?,
                ));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// `None` only if the file does not exist; a read error is an error, never "absent".
fn snapshot(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("backup {}", path.display())),
    }
}

/// Original bytes of every touched file; `None` = the file did not exist.
pub type Backup = BTreeMap<String, Option<Vec<u8>>>;

pub fn apply(root: &Path, ops: &[Op], backup: &mut Backup) -> Result<()> {
    for op in ops {
        if op.is_workflow() {
            for (name, text) in workflows(root)? {
                let new = if let Some(w) = &op.workflow_step {
                    crate::gha::insert(&name, &text, &w.uses, w.comment.as_deref())
                } else if let Some(w) = &op.workflow_input {
                    let value = w
                        .value
                        .as_deref()
                        .context("HCS-025: workflow_input without value")?;
                    crate::gha::set_input(&name, &text, &w.uses, &w.key, value)
                } else if let Some(w) = &op.workflow_env {
                    crate::gha::set_env(&name, &text, &w.key, &w.value)
                } else if let Some(w) = &op.workflow_install {
                    crate::gha::replace_install(
                        &name,
                        &text,
                        &w.uses,
                        w.comment.as_deref(),
                        &w.tools,
                    )
                } else {
                    None
                };
                if let Some(new) = new {
                    let rel = format!("{}/{name}", crate::gha::WORKFLOWS);
                    let path = root.join(&rel);
                    if let std::collections::btree_map::Entry::Vacant(e) = backup.entry(rel) {
                        e.insert(snapshot(&path)?);
                    }
                    write_in(root, &path, new)?;
                }
            }
            continue;
        }
        if let Some(d) = &op.dockerfile_chef {
            // HCS-034: only an eligible regular file is rewritten; otherwise nothing changes.
            let rel = crate::dockerfile::FILE;
            let path = root.join(rel);
            if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                continue;
            }
            let text = fs::read_to_string(&path).with_context(|| format!("read {rel}"))?;
            if let Some(new) = crate::dockerfile::chef(&text, &d.version) {
                if let std::collections::btree_map::Entry::Vacant(e) = backup.entry(rel.into()) {
                    e.insert(snapshot(&path)?);
                }
                write_in(root, &path, new)?;
            }
            continue;
        }
        let path = root.join(&op.file);
        if let std::collections::btree_map::Entry::Vacant(e) = backup.entry(op.file.clone()) {
            e.insert(snapshot(&path)?);
        }
        let mut doc = load(&path)?;
        for (k, v) in &op.set {
            set_key(&mut doc, k, to_edit(v)?)?;
        }
        refuse_links_below(root, &path)?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        write_atomic(&path, doc.to_string())?;
    }
    Ok(())
}

/// Restores every file byte-for-byte; removes files (and the `.cargo` dir) the apply created.
pub fn rollback(root: &Path, backup: &Backup) -> Result<()> {
    for (file, orig) in backup {
        let path = root.join(file);
        match orig {
            Some(bytes) => write_in(root, &path, bytes)?,
            None => {
                let _ = fs::remove_file(&path);
                if let Some(dir) = path.parent().filter(|d| *d != root) {
                    let _ = fs::remove_dir(dir); // only succeeds if empty
                }
            }
        }
    }
    Ok(())
}

pub fn apply_recipe(root: &Path, r: &Recipe) -> Result<Backup> {
    let mut b = Backup::new();
    if let Err(e) = apply(root, &r.apply, &mut b) {
        // Never leave a half-applied recipe behind.
        rollback(root, &b).context("rollback after failed apply")?;
        return Err(e);
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("hopla-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn write_atomic_replaces_the_whole_file_keeps_its_mode_and_leaves_nothing_behind_hcs028() {
        let d = scratch("atomic");
        let p = d.join("Cargo.toml");
        fs::write(&p, "old content, longer than the new one\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
        }
        write_atomic(&p, "new\n").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "new\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o640
            );
        }
        // A new file is created too, and no temporary file is left in either case.
        write_atomic(&d.join("config.toml"), "x = 1\n").unwrap();
        let mut names: Vec<_> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["Cargo.toml", "config.toml"]);
        fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_never_writes_through_a_link_hcs028() {
        use std::os::unix::fs::symlink;
        let d = scratch("atomic-link");
        let outside = d.join("outside.txt");
        fs::write(&outside, "keep").unwrap();
        let proj = d.join("p");
        fs::create_dir(&proj).unwrap();
        let p = proj.join("Cargo.toml");
        // The target is a link: refused, the linked file is untouched.
        symlink(&outside, &p).unwrap();
        let err = write_atomic(&p, "x").unwrap_err();
        assert!(format!("{err:#}").contains("HCS-028"), "{err:#}");
        assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
        // The temporary name is a planted link: replaced, never followed.
        fs::remove_file(&p).unwrap();
        fs::write(&p, "old").unwrap();
        let tmp = proj.join(".Cargo.toml.hopla-tmp");
        symlink(&outside, &tmp).unwrap();
        write_atomic(&p, "new").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "new");
        assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
        assert!(fs::symlink_metadata(&tmp).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_directory_on_the_way_is_refused_before_any_write_hcs028() {
        use std::os::unix::fs::symlink;
        let d = scratch("dir-link");
        let outside = d.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("config.toml"), "keep").unwrap();
        let proj = d.join("p");
        fs::create_dir(&proj).unwrap();
        symlink(&outside, proj.join(".cargo")).unwrap();
        let p = proj.join(".cargo").join("config.toml");
        let err = write_atomic(&p, "x").unwrap_err();
        assert!(format!("{err:#}").contains("HCS-028"), "{err:#}");
        assert!(refuse_links_below(&proj, &p).is_err());
        assert!(refuse_links_below(&proj, &proj.join(".cargo/sub/f")).is_err());
        assert_eq!(
            fs::read_to_string(outside.join("config.toml")).unwrap(),
            "keep"
        );
        assert_eq!(
            fs::read_dir(&outside).unwrap().count(),
            1,
            "no temporary file left outside"
        );
        assert!(write_in(&proj, &proj.join(".cargo/sub/f"), "x").is_err());
        // A real directory is fine, and so is a link above the project root (macOS `/var`).
        fs::create_dir(proj.join("real")).unwrap();
        assert!(refuse_links_below(&proj, &proj.join("real/f")).is_ok());
        write_atomic(&proj.join("real/f"), "ok").unwrap();
        symlink(&proj, d.join("alias")).unwrap();
        let alias = d.join("alias");
        write_in(&alias, &alias.join("real/g"), "ok").unwrap();
        assert_eq!(fs::read_to_string(proj.join("real/g")).unwrap(), "ok");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn every_detect_entry_must_hold_hcs020() {
        let d = scratch("detect-and");
        let cond =
            |var: &str| -> Cond { toml::from_str(&format!("env_unset = \"{var}\"")).unwrap() };
        let conds = [cond("HOPLA_A"), cond("HOPLA_B")];
        let none = |_: &str| None;
        assert!(detect(&d, &conds, &none).unwrap());
        // One entry that does not hold is enough to make the recipe not apply.
        let b_set = |n: &str| (n == "HOPLA_B").then(|| "1".to_string());
        assert!(!detect(&d, &conds, &b_set).unwrap());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn cargo_unset_sees_every_config_cargo_reads_and_its_variables_hcs020() {
        let d = scratch("cargo-unset");
        let proj = d.join("ws").join("p");
        fs::create_dir_all(&proj).unwrap();
        let none = |_: &str| None;
        let key = "profile.dev.debug";
        assert!(cargo_unset(&proj, key, &none).unwrap());
        // The variable Cargo maps to the key, and the wrapper's short name.
        let var = |n: &str| (n == "CARGO_PROFILE_DEV_DEBUG").then(|| "0".to_string());
        assert!(!cargo_unset(&proj, key, &var).unwrap());
        let wrap = |n: &str| (n == "RUSTC_WRAPPER").then(|| "sccache".to_string());
        assert!(!cargo_unset(&proj, "build.rustc-wrapper", &wrap).unwrap());
        let empty = |n: &str| (n == "CARGO_PROFILE_DEV_DEBUG").then(String::new);
        assert!(
            cargo_unset(&proj, key, &empty).unwrap(),
            "an empty value sets nothing"
        );
        // A config in a parent directory, legacy name included.
        fs::create_dir_all(d.join("ws/.cargo")).unwrap();
        fs::write(d.join("ws/.cargo/config"), "[profile.dev]\ndebug = true\n").unwrap();
        assert!(!cargo_unset(&proj, key, &none).unwrap());
        fs::remove_dir_all(d.join("ws/.cargo")).unwrap();
        // $CARGO_HOME.
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        fs::write(
            home.join("config.toml"),
            "[profile.dev.package.\"*\"]\ndebug = 1\n",
        )
        .unwrap();
        let h = home.to_string_lossy().into_owned();
        let ch = move |n: &str| (n == "CARGO_HOME").then(|| h.clone());
        assert!(!cargo_unset(&proj, "profile.dev.package.*.debug", &ch).unwrap());
        assert!(cargo_unset(&proj, key, &ch).unwrap());
        assert_eq!(
            cargo_env_names("profile.dev.package.*.debug"),
            Vec::<String>::new()
        );
        assert_eq!(
            cargo_env_names("build.rustc-wrapper"),
            ["CARGO_BUILD_RUSTC_WRAPPER", "RUSTC_WRAPPER"]
        );
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn set_preserves_formatting_and_uses_implicit_parent() {
        let mut d: DocumentMut = "# keep me\n[package]\nname = \"x\"  # comment\n"
            .parse()
            .unwrap();
        set_key(
            &mut d,
            "profile.dev.debug",
            toml_edit::value("line-tables-only"),
        )
        .unwrap();
        let s = d.to_string();
        assert!(
            s.starts_with("# keep me\n[package]\nname = \"x\"  # comment\n"),
            "{s}"
        );
        assert!(
            s.contains("[profile.dev]\ndebug = \"line-tables-only\""),
            "{s}"
        );
        assert!(!s.contains("[profile]\n"), "{s}");
        assert!(has_key(&d, "profile.dev.debug"));
        assert!(!has_key(&d, "profile.release"));
    }
}
