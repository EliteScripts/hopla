//! Recipe format v2 (SPEC.md §1–5): static validation only.
//! Evidence-based status lives in `evidence.rs`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: u32 = 2;
/// HCS-022: the only files a recipe may read or modify.
pub const ALLOWED_FILES: [&str; 2] = ["Cargo.toml", ".cargo/config.toml"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Compilation,
    Development,
    Ai,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    Cold,
    Warm,
    Incremental,
    Ci,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Applies {
    pub tool: String,
    pub rustc: String,
    pub os: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cond {
    pub file: Option<String>,
    pub missing: Option<String>,
    pub present: Option<String>,
    pub env_unset: Option<String>,
    /// HCS-024: a non-release workflow runs cargo and lacks this action.
    pub workflow_missing: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Op {
    pub file: String,
    #[serde(default)]
    pub set: toml::Table,
    /// HCS-024: insert this step in GitHub Actions workflows (`file` = `.github/workflows`).
    pub workflow_step: Option<WorkflowStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowStep {
    /// `owner/repo@<40-hex commit sha>`: actions are pinned by commit.
    pub uses: String,
    pub comment: Option<String>,
}

/// HCS-024: `owner/repo@<full commit sha>`.
pub fn pinned_action(s: &str) -> bool {
    let Some((name, sha)) = s.split_once('@') else {
        return false;
    };
    let ok = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    matches!(name.split_once('/'), Some((o, r)) if ok(o) && ok(r))
        && sha.len() == 40
        && sha
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verify {
    pub run: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bench {
    pub env: BTreeMap<String, String>,
    pub scenarios: Vec<Scenario>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub url: String,
    pub quote: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub schema: u32,
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub applies: Applies,
    #[serde(default)]
    pub requires: Vec<String>,
    pub detect: Vec<Cond>,
    pub apply: Vec<Op>,
    pub verify: Verify,
    pub bench: Option<Bench>,
    pub source: Vec<Source>,
    pub deprecated: Option<String>,
}

/// A rule violation, always tied to a SPEC.md rule id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Violation {
    pub rule: &'static str,
    pub msg: String,
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.rule, self.msg)
    }
}

pub fn v(rule: &'static str, msg: impl Into<String>) -> Violation {
    Violation {
        rule,
        msg: msg.into(),
    }
}

pub fn is_kebab(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// HCS-022 key path: dot-separated, segments `[A-Za-z0-9_-]+`.
pub fn key_path(s: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = s.split('.').collect();
    parts
        .iter()
        .all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .then_some(parts)
}

/// HCS-010 prefix match: exact, or prefix followed by `/` (so `.../sccache` never matches `.../sccache-evil`).
pub fn url_allowed(url: &str, prefixes: &[String]) -> bool {
    prefixes.iter().any(|p| {
        url == p
            || (url.starts_with(p.as_str())
                && (p.ends_with('/') || url[p.len()..].starts_with('/')))
    })
}

fn is_scalar(v: &toml::Value) -> bool {
    matches!(
        v,
        toml::Value::String(_)
            | toml::Value::Integer(_)
            | toml::Value::Float(_)
            | toml::Value::Boolean(_)
    )
}

impl Recipe {
    pub fn validate(&self, file_stem: &str, official: &[String]) -> Vec<Violation> {
        let mut e = Vec::new();
        if self.schema != SCHEMA {
            e.push(v(
                "HCS-002",
                format!("schema {} unsupported, expected {SCHEMA}", self.schema),
            ));
        }
        if !is_kebab(&self.id) || self.id != file_stem {
            e.push(v(
                "HCS-001",
                format!(
                    "id `{}` must be kebab-case and equal file stem `{file_stem}`",
                    self.id
                ),
            ));
        }
        let n = self.title.chars().count();
        if n == 0 || n > 72 {
            e.push(v("HCS-003", format!("title must be 1-72 chars, got {n}")));
        }
        if self.source.is_empty() {
            e.push(v("HCS-010", "at least one source required"));
        }
        for s in &self.source {
            if !s.url.starts_with("https://") || !url_allowed(&s.url, official) {
                e.push(v(
                    "HCS-010",
                    format!("not an allowed official source: {}", s.url),
                ));
            }
            let q = s.quote.chars().count();
            if q == 0 || q > 200 {
                e.push(v(
                    "HCS-011",
                    format!("quote must be 1-200 chars ({})", s.url),
                ));
            }
        }
        if self.detect.is_empty() {
            e.push(v("HCS-020", "detect must not be empty"));
        }
        for (i, c) in self.detect.iter().enumerate() {
            let preds = [
                c.missing.is_some(),
                c.present.is_some(),
                c.env_unset.is_some(),
                c.workflow_missing.is_some(),
            ]
            .iter()
            .filter(|b| **b)
            .count();
            if preds != 1 {
                e.push(v(
                    "HCS-020",
                    format!("detect[{i}] needs exactly one predicate"),
                ));
            }
            let needs_file = c.missing.is_some() || c.present.is_some();
            match (&c.file, needs_file) {
                (Some(f), true) if !ALLOWED_FILES.contains(&f.as_str()) => {
                    e.push(v("HCS-022", format!("detect[{i}] file `{f}` not allowed")))
                }
                (None, true) => e.push(v(
                    "HCS-020",
                    format!("detect[{i}] missing/present needs `file`"),
                )),
                (Some(_), false) => e.push(v(
                    "HCS-020",
                    format!("detect[{i}] env_unset/workflow_missing take no `file`"),
                )),
                _ => {}
            }
            for k in [&c.missing, &c.present].into_iter().flatten() {
                if key_path(k).is_none() {
                    e.push(v("HCS-022", format!("detect[{i}] invalid key path `{k}`")));
                }
            }
        }
        if self.apply.is_empty() {
            e.push(v("HCS-021", "apply must not be empty"));
        }
        for (i, op) in self.apply.iter().enumerate() {
            if let Some(w) = &op.workflow_step {
                if op.file != crate::gha::WORKFLOWS || !op.set.is_empty() {
                    e.push(v(
                        "HCS-024",
                        format!(
                            "apply[{i}] workflow_step needs file = \"{}\" and no set",
                            crate::gha::WORKFLOWS
                        ),
                    ));
                }
                if !w.comment.as_deref().is_none_or(|c| {
                    (1..=40).contains(&c.len())
                        && c.chars()
                            .all(|x| x.is_ascii_alphanumeric() || "._+-".contains(x))
                }) {
                    e.push(v(
                        "HCS-024",
                        format!("apply[{i}] comment must be a short tag like v2.9.3"),
                    ));
                }
                if !pinned_action(&w.uses) {
                    e.push(v(
                        "HCS-024",
                        format!(
                            "apply[{i}] `{}` must be owner/repo@<full commit sha>",
                            w.uses
                        ),
                    ));
                }
                continue;
            }
            if !ALLOWED_FILES.contains(&op.file.as_str()) {
                e.push(v(
                    "HCS-022",
                    format!("apply[{i}] file `{}` not allowed", op.file),
                ));
            }
            if op.set.is_empty() {
                e.push(v("HCS-021", format!("apply[{i}] set is empty")));
            }
            for (k, val) in &op.set {
                if key_path(k).is_none() {
                    e.push(v("HCS-022", format!("apply[{i}] invalid key path `{k}`")));
                }
                if !is_scalar(val) {
                    e.push(v("HCS-021", format!("apply[{i}] `{k}` must be a scalar")));
                }
            }
        }
        // HCS-024: detect and apply name the same actions, or apply could leave detect true.
        let mut detected: Vec<&str> = self
            .detect
            .iter()
            .filter_map(|c| c.workflow_missing.as_deref())
            .collect();
        let mut applied: Vec<&str> = self
            .apply
            .iter()
            .filter_map(|o| o.workflow_step.as_ref())
            .map(|w| w.uses.split('@').next().unwrap_or(""))
            .collect();
        detected.sort_unstable();
        applied.sort_unstable();
        if detected != applied {
            e.push(v(
                "HCS-024",
                "workflow_missing and workflow_step must name the same actions",
            ));
        }
        if self.verify.run.iter().all(|c| c.trim().is_empty()) {
            e.push(v("HCS-030", "verify.run must not be empty"));
        }
        if let Some(b) = &self.bench {
            // `ci` is measured on real CI runners: no env reproduces a workflow change (HCS-043).
            let ci_only = !b.scenarios.is_empty() && b.scenarios.iter().all(|s| *s == Scenario::Ci);
            if b.scenarios.is_empty() || (b.env.is_empty() && !ci_only) {
                e.push(v(
                    "HCS-040",
                    "bench needs scenarios, and env unless all scenarios are ci",
                ));
            }
        }
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../catalog/recipes/rust-dev-debuginfo-reduce.toml");

    fn official() -> Vec<String> {
        vec![
            "https://doc.rust-lang.org/".into(),
            "https://github.com/mozilla/sccache".into(),
        ]
    }

    fn sample() -> Recipe {
        toml::from_str(SAMPLE).unwrap()
    }

    #[test]
    fn sample_is_valid() {
        assert_eq!(
            sample().validate("rust-dev-debuginfo-reduce", &official()),
            vec![]
        );
    }

    #[test]
    fn unknown_field_rejected_hcs002() {
        assert!(toml::from_str::<Recipe>(&format!("description = \"prose\"\n{SAMPLE}")).is_err());
    }

    #[test]
    fn rules_fire() {
        let rules = |r: &Recipe| {
            r.validate("rust-dev-debuginfo-reduce", &official())
                .into_iter()
                .map(|v| v.rule)
                .collect::<Vec<_>>()
        };
        let mut r = sample();
        r.title = "x".repeat(73);
        assert_eq!(rules(&r), ["HCS-003"]);
        let mut r = sample();
        r.source[0].url = "https://example.com/blog".into();
        assert_eq!(rules(&r), ["HCS-010"]);
        let mut r = sample();
        r.apply[0].file = "build.rs".into();
        assert_eq!(rules(&r), ["HCS-022"]);
        let mut r = sample();
        r.apply[0]
            .set
            .insert("profile.dev.x".into(), toml::Value::Array(vec![]));
        assert_eq!(rules(&r), ["HCS-021"]);
        let mut r = sample();
        r.detect[0].present = Some("a.b".into());
        assert_eq!(rules(&r), ["HCS-020"]);
        assert!(!sample().validate("other-name", &official()).is_empty());
    }

    #[test]
    fn workflow_actions_must_be_pinned_by_commit_hcs024() {
        assert!(pinned_action(
            "Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0"
        ));
        for bad in [
            "Swatinem/rust-cache@v2",
            "Swatinem/rust-cache",
            "a@d1527c8f67ef9af357290475d4af4b0fab8f12e0",
            "o/r@D1527C8F67EF9AF357290475D4AF4B0FAB8F12E0",
            "o/r x@d1527c8f67ef9af357290475d4af4b0fab8f12e0",
        ] {
            assert!(!pinned_action(bad), "{bad}");
        }
    }

    #[test]
    fn workflow_detect_and_apply_must_match_hcs024() {
        let rc = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalog/recipes/rust-ci-rust-cache.toml"
        ))
        .unwrap();
        let ok: Recipe = toml::from_str(&rc).unwrap();
        assert!(
            ok.validate("rust-ci-rust-cache", &[])
                .iter()
                .all(|x| x.rule != "HCS-024")
        );
        for (from, to) in [
            (
                "workflow_missing = \"Swatinem/rust-cache\"",
                "workflow_missing = \"other/action\"",
            ),
            ("comment = \"v2.9.3\"", "comment = \"v2\\n  evil: true\""),
        ] {
            let bad: Recipe = toml::from_str(&rc.replace(from, to)).unwrap();
            assert!(
                bad.validate("rust-ci-rust-cache", &[])
                    .iter()
                    .any(|x| x.rule == "HCS-024"),
                "{to}"
            );
        }
    }

    #[test]
    fn url_prefix_is_strict() {
        let p = official();
        assert!(url_allowed("https://github.com/mozilla/sccache", &p));
        assert!(url_allowed(
            "https://github.com/mozilla/sccache/blob/main/README.md",
            &p
        ));
        assert!(!url_allowed("https://github.com/mozilla/sccache-evil", &p));
        assert!(!url_allowed("https://doc.rust-lang.org.evil.com/", &p));
    }
}
