//! Deterministic gates: source quotes (HCS-011) and apply/rollback roundtrip + verify (HCS-023/030).

use crate::evidence::{
    FixtureResult, RoundtripEvidence, SourceCheck, SourcesEvidence, VerifyResult, today,
};
use crate::ops;
use crate::recipe::Recipe;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

/// HCS-011 normalization: drop script/style and tags, decode common entities, lowercase, drop all whitespace.
pub fn normalize(html: &str) -> String {
    let mut s = String::with_capacity(html.len());
    let lower = html.to_lowercase();
    let mut i = 0;
    let b = lower.as_bytes();
    while i < b.len() {
        if b[i] == b'<' {
            for tag in ["script", "style"] {
                if lower[i + 1..].starts_with(tag)
                    && let Some(end) = lower[i..].find(&format!("</{tag}"))
                {
                    i += end;
                }
            }
            match lower[i..].find('>') {
                Some(end) => i += end + 1,
                None => break,
            }
            continue;
        }
        let ch = lower[i..].chars().next().unwrap_or(' ');
        s.push(ch);
        i += ch.len_utf8();
    }
    let s = s
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn quote_found(page: &str, quote: &str) -> bool {
    let q = normalize(quote);
    !q.is_empty() && normalize(page).contains(&q)
}

/// Fetch through the system curl: no TLS stack in our binary, https only, bounded time.
pub(crate) fn fetch(url: &str) -> Result<String> {
    let out = Command::new("curl")
        .args([
            "-sSfL",
            "--proto",
            "=https",
            "--max-time",
            "30",
            "--retry",
            "2",
            "-A",
            "hopla-catalog-check",
            url,
        ])
        .output()
        .context("curl not found")?;
    anyhow::ensure!(
        out.status.success(),
        "fetch failed: {url}: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn check_sources(
    r: &Recipe,
    recipe_sha: &str,
    cache: &mut BTreeMap<String, Result<String, String>>,
) -> SourcesEvidence {
    let results = r
        .source
        .iter()
        .map(|s| {
            let page = cache
                .entry(s.url.clone())
                .or_insert_with(|| fetch(&s.url).map_err(|e| e.to_string()));
            SourceCheck {
                url: s.url.clone(),
                found: page.as_ref().is_ok_and(|p| quote_found(p, &s.quote)),
            }
        })
        .collect();
    SourcesEvidence {
        recipe_sha256: recipe_sha.into(),
        checked: today(),
        results,
    }
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let (from, to) = (e.path(), dst.join(e.file_name()));
        if e.file_type()?.is_dir() {
            if e.file_name() != "target" {
                copy_dir(&from, &to)?;
            }
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.insert(p.strip_prefix(root).unwrap().join(""), Vec::new()); // directories count too
                walk(root, &p, out);
            } else if let Ok(b) = fs::read(&p) {
                out.insert(p.strip_prefix(root).unwrap().to_path_buf(), b);
            }
        }
    }
    let mut m = BTreeMap::new();
    walk(root, root, &mut m);
    m
}

/// A program of that name is in PATH (`sccache.exe` for `sccache` on Windows).
pub(crate) fn in_path(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| in_dirs(bin, std::env::split_paths(&p)))
}

fn in_dirs(bin: &str, dirs: impl IntoIterator<Item = PathBuf>) -> bool {
    let exe = format!("{bin}{}", std::env::consts::EXE_SUFFIX);
    dirs.into_iter()
        .any(|d| d.join(bin).is_file() || d.join(&exe).is_file())
}

fn run_verify(r: &Recipe, dir: &Path, target: &Path) -> VerifyResult {
    if r.requires.iter().any(|b| !in_path(b)) {
        return VerifyResult::Skipped; // HCS-031
    }
    for line in &r.verify.run {
        let mut parts = line.split_whitespace();
        let Some(prog) = parts.next() else { continue };
        let mut cmd = Command::new(prog);
        cmd.args(parts)
            .current_dir(dir)
            .env("CARGO_TARGET_DIR", target)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        // Detect conditions on env assume a clean env: make it so.
        for c in &r.detect {
            if let Some(var) = &c.env_unset {
                cmd.env_remove(var);
            }
            for var in c.cargo_unset.iter().flat_map(|k| ops::cargo_env_names(k)) {
                cmd.env_remove(var);
            }
        }
        match cmd.output() {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                eprintln!(
                    "verify `{line}` failed in {}:\n{}",
                    dir.display(),
                    err.lines()
                        .rev()
                        .take(15)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                return VerifyResult::Fail;
            }
            Err(_) => return VerifyResult::Fail,
        }
    }
    VerifyResult::Pass
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// Runs HCS-023 (+ HCS-030 when `build`) on every fixture. Fixtures are copied; originals are never touched.
pub fn roundtrip(
    r: &Recipe,
    recipe_sha: &str,
    fixtures: &Path,
    build: bool,
) -> Result<RoundtripEvidence> {
    let mut results = Vec::new();
    let mut dirs: Vec<PathBuf> = fs::read_dir(fixtures)
        .with_context(|| format!("read {}", fixtures.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            crate::recipe::manifests(&r.applies.tool)
                .iter()
                .any(|m| p.join(m).is_file())
        })
        .collect();
    dirs.sort();
    let clean_env = |_: &str| None; // fixtures are evaluated against a clean environment
    for src in dirs {
        let name = src.file_name().unwrap().to_string_lossy().into_owned();
        let tmp = std::env::temp_dir().join(format!(
            "hopla-rt-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let work = tmp.join("project");
        copy_dir(&src, &work)?;
        let detected = ops::detect(&work, &r.detect, &clean_env)?;
        let mut res = FixtureResult {
            fixture: name,
            detected,
            apply_clears_detect: false,
            idempotent: false,
            rollback_identical: false,
            verify: VerifyResult::NotRun,
        };
        if detected {
            let before = snapshot(&work);
            let backup = ops::apply_recipe(&work, r)?;
            res.apply_clears_detect = !ops::detect(&work, &r.detect, &clean_env)?;
            let once = snapshot(&work);
            let mut ignored = ops::Backup::new();
            ops::apply(&work, &r.apply, &mut ignored)?;
            res.idempotent = snapshot(&work) == once;
            if build {
                // Verify on a copy: builds create files (Cargo.lock) that must not pollute the rollback check.
                let vdir = tmp.join("verify");
                copy_dir(&work, &vdir)?;
                res.verify = run_verify(r, &vdir, &tmp.join("target"));
            }
            ops::rollback(&work, &backup)?;
            res.rollback_identical = snapshot(&work) == before;
        }
        results.push(res);
        let _ = fs::remove_dir_all(&tmp);
    }
    Ok(RoundtripEvidence {
        recipe_sha256: recipe_sha.into(),
        checked: today(),
        hopla_version: env!("CARGO_PKG_VERSION").into(),
        fixtures: results,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_ignores_markup_and_spacing() {
        let page = "<p><code>\"line-tables-only\"</code> : line   tables&nbsp;only</p><script>var x='line tables only'</script>";
        assert!(quote_found(page, "\"line-tables-only\": line tables only"));
        assert!(!quote_found("<p>full debug</p>", "line tables only"));
        assert!(!quote_found(page, "   "));
    }
}

#[cfg(test)]
mod gate_tests {
    use super::*;

    fn fixtures() -> PathBuf {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalog/fixtures"
        ))
    }

    fn recipe() -> Recipe {
        toml::from_str(include_str!(
            "../../../catalog/recipes/rust-dev-debuginfo-reduce.toml"
        ))
        .unwrap()
    }

    #[test]
    fn a_required_tool_is_found_with_its_system_suffix_hcs031() {
        let d = std::env::temp_dir().join(format!("hopla-inpath-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = format!("tool{}", std::env::consts::EXE_SUFFIX);
        std::fs::write(d.join(exe), b"").unwrap();
        assert!(in_dirs("tool", [d.clone()]));
        assert!(!in_dirs("other", [d.clone()]));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn roundtrip_passes_and_never_touches_fixtures() {
        let before = snapshot(&fixtures());
        let ev = roundtrip(&recipe(), "x", &fixtures(), false).unwrap();
        assert!(ev.fixtures.iter().any(|f| f.detected));
        assert!(
            ev.fixtures
                .iter()
                .filter(|f| f.detected)
                .all(|f| f.apply_clears_detect && f.idempotent && f.rollback_identical)
        );
        assert_eq!(
            snapshot(&fixtures()),
            before,
            "fixtures must stay untouched"
        );
    }

    #[test]
    fn apply_that_does_not_clear_detect_is_caught() {
        let mut r = recipe();
        r.detect[0].missing = Some("profile.dev.opt-level".into()); // apply sets debug, not opt-level
        let ev = roundtrip(&r, "x", &fixtures(), false).unwrap();
        assert!(
            ev.fixtures
                .iter()
                .filter(|f| f.detected)
                .all(|f| !f.apply_clears_detect)
        );
    }
}
