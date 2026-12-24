//! Recipe format v2 (SPEC.md §1–5): static validation only.
//! Evidence-based status lives in `evidence.rs`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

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

/// HCS-008: what a change costs besides build time. A closed list, so the words are the
/// engine's, never prose in a recipe (HCS-003).
/// Each variant names what the change takes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tradeoff {
    #[serde(rename = "no-debugger-variables")]
    DebuggerVariables,
    #[serde(rename = "no-backtrace-lines")]
    BacktraceLines,
    #[serde(rename = "no-dependency-debuginfo")]
    DependencyDebuginfo,
}

impl Tradeoff {
    pub fn text(self) -> &'static str {
        match self {
            Tradeoff::DebuggerVariables => "debuggers show no variables or function parameters",
            Tradeoff::BacktraceLines => "backtraces show no file or line numbers",
            Tradeoff::DependencyDebuginfo => {
                "in dependencies' code, debuggers show no variables and backtraces no file or line numbers"
            }
        }
    }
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
    /// HCS-020: Cargo would take this key from no config file it reads and no variable (`.cargo/config.toml`
    /// overrides Cargo.toml, the environment overrides both).
    pub cargo_unset: Option<String>,
    /// HCS-024: a non-release workflow runs cargo and lacks this action.
    pub workflow_missing: Option<String>,
    /// HCS-025: a non-release workflow has a step using `uses` without the `key` input.
    pub workflow_input_missing: Option<WorkflowInput>,
    /// HCS-020: at least one of these project files exists (relative, no `..`).
    pub exists_any: Option<Vec<String>>,
    /// HCS-026: a non-release workflow runs cargo and never mentions this variable.
    pub workflow_env_missing: Option<String>,
    /// HCS-027: no workflow uses this action (`owner/repo`): keeps alternative recipes apart.
    pub workflow_without: Option<String>,
    /// HCS-033: a non-release workflow has a plain `cargo install <tool>` step for one of these.
    pub workflow_cargo_install: Option<Vec<String>>,
    /// HCS-034: the root `Dockerfile` is eligible for cargo-chef (only `true` is valid).
    pub dockerfile_chef: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Op {
    pub file: String,
    #[serde(default)]
    pub set: toml::Table,
    /// HCS-024: insert this step in GitHub Actions workflows (`file` = `.github/workflows`).
    pub workflow_step: Option<WorkflowStep>,
    /// HCS-025: add `key: value` under `with:` of steps using `uses`.
    pub workflow_input: Option<WorkflowInput>,
    /// HCS-026: add `key: "value"` to the workflow-level `env:`.
    pub workflow_env: Option<WorkflowEnv>,
    /// HCS-033: replace plain `cargo install <tool>` steps by a pinned install-action step.
    pub workflow_install: Option<WorkflowInstall>,
    /// HCS-034: split the root `Dockerfile` build stage with cargo-chef (`file` = `Dockerfile`).
    pub dockerfile_chef: Option<DockerfileChef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockerfileChef {
    /// An exact cargo-chef release, `MAJOR.MINOR.PATCH` (`cargo install --version` installs exactly it).
    pub version: String,
}

/// HCS-034: `MAJOR.MINOR.PATCH`, digits only.
fn exact_version(v: &str) -> bool {
    let p: Vec<&str> = v.split('.').collect();
    p.len() == 3
        && p.iter()
            .all(|x| (1..=6).contains(&x.len()) && x.chars().all(|c| c.is_ascii_digit()))
}

impl Op {
    /// The op edits GitHub Actions workflows (HCS-024..026, HCS-033), not a TOML file.
    pub fn is_workflow(&self) -> bool {
        self.workflow_ops() > 0
    }

    fn workflow_ops(&self) -> usize {
        [
            self.workflow_step.is_some(),
            self.workflow_input.is_some(),
            self.workflow_env.is_some(),
            self.workflow_install.is_some(),
        ]
        .iter()
        .filter(|b| **b)
        .count()
    }
}

/// The only action HCS-033 writes: its `tool` and `fallback` inputs are specific to it.
pub const INSTALL_ACTION: &str = "taiki-e/install-action";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowInstall {
    /// `taiki-e/install-action@<40-hex commit sha>`.
    pub uses: String,
    pub comment: Option<String>,
    /// Crate names installed by `cargo install`, as the action knows them.
    pub tools: Vec<String>,
}

/// HCS-033: a crate name, `[a-z][a-z0-9_-]*`, at most 64 chars.
fn crate_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c))
}

/// HCS-024, HCS-033: a short version tag like `v2.9.3`.
fn tag_ok(c: &str) -> bool {
    (1..=40).contains(&c.len())
        && c.chars()
            .all(|x| x.is_ascii_alphanumeric() || "._+-".contains(x))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowEnv {
    pub key: String,
    pub value: String,
}

/// HCS-026: an environment variable name, `[A-Z][A-Z0-9_]*`, at most 64 chars.
fn env_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_uppercase())
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct WorkflowInput {
    /// `owner/repo`: any version of the action.
    pub uses: String,
    pub key: String,
    /// Required in `apply`, absent in `detect`.
    pub value: Option<String>,
}

/// HCS-025: input names and values are short plain tokens (no quoting, no YAML syntax).
fn plain_token(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        && !s.starts_with(['-', '.'])
}

/// HCS-020: a relative project path without `..`, `.` segments or backslashes.
fn safe_rel_path(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('/')
        && !s.contains('\\')
        && s.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowStep {
    /// `owner/repo@<40-hex commit sha>`: actions are pinned by commit.
    pub uses: String,
    pub comment: Option<String>,
}

/// HCS-005: project manifests of each supported tool; a fixture or project is in scope if it has one.
pub fn manifests(tool: &str) -> &'static [&'static str] {
    match tool {
        "cargo" => &["Cargo.toml"],
        _ => &[],
    }
}

/// HCS-006: the systems a recipe can list.
pub const SYSTEMS: [&str; 3] = ["linux", "macos", "windows"];

pub type Version = (u32, u32, u32);

/// `1.80`, `1.80.0`, also with a suffix (`1.80.0-x86_64-unknown-linux-gnu`, `1.80.0 (hash date)`).
pub fn parse_version(s: &str) -> Option<Version> {
    let core = s.split(['-', ' ']).next()?;
    let mut it = core.split('.').map(|x| x.parse::<u32>().ok());
    let v = (it.next()??, it.next()??, it.next().unwrap_or(Some(0))?);
    it.next().is_none().then_some(v)
}

/// HCS-007: `*` is `Some(None)`, `>=X.Y[.Z]` is `Some(Some(min))`, anything else `None`.
pub fn rustc_min(spec: &str) -> Option<Option<Version>> {
    if spec == "*" {
        return Some(None);
    }
    let v = spec.strip_prefix(">=")?;
    (!v.contains(['-', ' ']))
        .then(|| parse_version(v))
        .flatten()
        .map(Some)
}

/// HCS-007: the rustc a project builds with. A version its `rust-toolchain.toml` or
/// `rust-toolchain` pins, in the project dir or a parent as rustup reads them; else the default
/// `rustc -V`, run outside the project so a toolchain file cannot trigger a download.
pub fn project_rustc(root: &Path) -> Option<Version> {
    for dir in root.ancestors() {
        for name in ["rust-toolchain.toml", "rust-toolchain"] {
            let Ok(text) = std::fs::read_to_string(dir.join(name)) else {
                continue;
            };
            let channel = match text.parse::<toml::Table>() {
                Ok(t) => t
                    .get("toolchain")
                    .and_then(|t| t.get("channel"))
                    .and_then(|c| c.as_str())
                    .map(str::to_string),
                Err(_) => Some(text.trim().to_string()), // legacy file: the channel alone
            };
            // A channel name (stable, beta, nightly) is resolved by rustup: ask rustc.
            if let Some(v) = channel.as_deref().and_then(parse_version) {
                return Some(v);
            }
            return default_rustc();
        }
    }
    default_rustc()
}

fn default_rustc() -> Option<Version> {
    let o = std::process::Command::new("rustc")
        .arg("-V")
        .current_dir(std::env::temp_dir())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    parse_version(
        String::from_utf8_lossy(&o.stdout)
            .trim()
            .strip_prefix("rustc ")?,
    )
}

fn show(v: Version) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// `owner/repo`, plain characters only.
fn action_name_ok(s: &str) -> bool {
    let ok = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    matches!(s.split_once('/'), Some((o, r)) if ok(o) && ok(r))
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
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Cargo settings that have no environment variable (e.g. `profile.dev.package.*.debug`),
    /// passed as `cargo --config` (HCS-040). Only `profile.*` keys, scalar values.
    #[serde(default)]
    pub config: BTreeMap<String, toml::Value>,
    pub scenarios: Vec<Scenario>,
}

impl Bench {
    /// `bench.config` as TOML literals, keyed by recipe key path: what evidence records.
    pub fn config_literals(&self) -> BTreeMap<String, String> {
        self.config
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), toml_literal(v)?)))
            .collect()
    }

    /// `["--config", "profile.dev.package.\"*\".debug=false", …]` for `cargo build`.
    pub fn cargo_config_args(&self) -> Vec<String> {
        self.config_literals()
            .iter()
            .flat_map(|(k, v)| ["--config".to_string(), format!("{}={v}", cargo_key(k))])
            .collect()
    }
}

/// A scalar as a TOML literal; `None` for tables, arrays and dates.
pub fn toml_literal(v: &toml::Value) -> Option<String> {
    match v {
        toml::Value::String(s) => Some(toml::Value::String(s.clone()).to_string()),
        toml::Value::Integer(_) | toml::Value::Float(_) | toml::Value::Boolean(_) => {
            Some(v.to_string())
        }
        _ => None,
    }
}

/// Recipe key path to a Cargo `--config` key: the `*` package segment is quoted.
pub fn cargo_key(k: &str) -> String {
    k.split('.')
        .map(|p| if p == "*" { "\"*\"" } else { p })
        .collect::<Vec<_>>()
        .join(".")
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
    #[serde(default)]
    pub tradeoffs: Vec<Tradeoff>,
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

/// HCS-022 key path: dot-separated, segments `[A-Za-z0-9_-]+`; `*` only right after `package`
/// (Cargo's "every non-workspace package", `[profile.dev.package."*"]`).
pub fn key_path(s: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = s.split('.').collect();
    parts
        .iter()
        .enumerate()
        .all(|(i, p)| {
            (*p == "*" && i > 0 && parts[i - 1] == "package" && i + 1 < parts.len())
                || (!p.is_empty()
                    && p.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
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
    /// HCS-006: every change goes to GitHub Actions workflows or the root Dockerfile, so the
    /// build it speeds up runs on the CI runner or in the container, not on the system running
    /// HOPLA.
    pub fn builds_elsewhere(&self) -> bool {
        self.apply
            .iter()
            .all(|o| o.file == ".github/workflows" || o.file == "Dockerfile")
    }

    /// HCS-006/007: why HOPLA does not offer the recipe on this system to a project built with
    /// `rustc`, or `None`.
    pub fn not_offered(&self, os: &str, rustc: Option<Version>) -> Option<String> {
        if !self.applies.os.iter().any(|x| x == os) {
            return Some(format!(
                "`{}` is proven on {} only, not on {os} (HCS-006)",
                self.id,
                self.applies.os.join(", ")
            ));
        }
        match (rustc_min(&self.applies.rustc).flatten(), rustc) {
            (Some(min), Some(v)) if v < min => Some(format!(
                "`{}` needs rustc >= {}, the project uses {} (HCS-007)",
                self.id,
                show(min),
                show(v)
            )),
            (Some(min), None) => Some(format!(
                "`{}` needs rustc >= {}, and rustc was not found (HCS-007)",
                self.id,
                show(min)
            )),
            _ => None,
        }
    }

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
        let mut codes = self.tradeoffs.clone();
        codes.sort();
        codes.dedup();
        if codes.len() != self.tradeoffs.len() {
            e.push(v("HCS-008", "tradeoffs must be distinct"));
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
        if manifests(&self.applies.tool).is_empty() {
            e.push(v(
                "HCS-005",
                format!("applies.tool `{}` must be cargo", self.applies.tool),
            ));
        }
        let os = &self.applies.os;
        if os.is_empty()
            || os.iter().any(|x| !SYSTEMS.contains(&x.as_str()))
            || (1..os.len()).any(|i| os[..i].contains(&os[i]))
        {
            e.push(v(
                "HCS-006",
                format!("applies.os must list distinct values of {SYSTEMS:?}"),
            ));
        }
        if rustc_min(&self.applies.rustc).is_none() {
            e.push(v(
                "HCS-007",
                format!(
                    "applies.rustc `{}` must be `*` or `>=X.Y[.Z]`",
                    self.applies.rustc
                ),
            ));
        }
        if self.detect.is_empty() {
            e.push(v("HCS-020", "detect must not be empty"));
        }
        for (i, c) in self.detect.iter().enumerate() {
            let preds = [
                c.missing.is_some(),
                c.present.is_some(),
                c.env_unset.is_some(),
                c.cargo_unset.is_some(),
                c.workflow_missing.is_some(),
                c.workflow_input_missing.is_some(),
                c.exists_any.is_some(),
                c.workflow_env_missing.is_some(),
                c.workflow_without.is_some(),
                c.workflow_cargo_install.is_some(),
                c.dockerfile_chef.is_some(),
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
                    format!("detect[{i}] only missing/present take a `file`"),
                )),
                _ => {}
            }
            if let Some(paths) = &c.exists_any
                && (paths.is_empty() || !paths.iter().all(|p| safe_rel_path(p)))
            {
                e.push(v(
                    "HCS-020",
                    format!("detect[{i}] exists_any needs relative paths"),
                ));
            }
            if c.workflow_without
                .as_deref()
                .is_some_and(|a| !action_name_ok(a))
            {
                e.push(v(
                    "HCS-027",
                    format!("detect[{i}] workflow_without needs owner/repo"),
                ));
            }
            if c.workflow_env_missing
                .as_deref()
                .is_some_and(|k| !env_name(k))
            {
                e.push(v(
                    "HCS-026",
                    format!("detect[{i}] workflow_env_missing needs a variable name"),
                ));
            }
            if let Some(w) = &c.workflow_input_missing
                && (w.value.is_some() || !action_name_ok(&w.uses) || !plain_token(&w.key))
            {
                e.push(v(
                    "HCS-025",
                    format!(
                        "detect[{i}] workflow_input_missing needs owner/repo and a key, no value"
                    ),
                ));
            }
            if c.dockerfile_chef == Some(false) {
                e.push(v(
                    "HCS-034",
                    format!("detect[{i}] dockerfile_chef can only be true"),
                ));
            }
            for k in [&c.missing, &c.present, &c.cargo_unset]
                .into_iter()
                .flatten()
            {
                if key_path(k).is_none() {
                    e.push(v("HCS-022", format!("detect[{i}] invalid key path `{k}`")));
                }
            }
        }
        if self.apply.is_empty() {
            e.push(v("HCS-021", "apply must not be empty"));
        }
        for (i, op) in self.apply.iter().enumerate() {
            if op.workflow_ops() > 1 {
                e.push(v(
                    "HCS-021",
                    format!("apply[{i}] has more than one workflow operation"),
                ));
            }
            if let Some(d) = &op.dockerfile_chef {
                if op.file != crate::dockerfile::FILE || !op.set.is_empty() || op.is_workflow() {
                    e.push(v(
                        "HCS-034",
                        format!(
                            "apply[{i}] dockerfile_chef needs file = \"{}\", no set and no workflow operation",
                            crate::dockerfile::FILE
                        ),
                    ));
                }
                if !exact_version(&d.version) {
                    e.push(v(
                        "HCS-034",
                        format!("apply[{i}] dockerfile_chef needs an exact version like 0.1.78"),
                    ));
                }
                continue;
            }
            if let Some(w) = &op.workflow_install {
                if op.file != crate::gha::WORKFLOWS || !op.set.is_empty() {
                    e.push(v(
                        "HCS-033",
                        format!(
                            "apply[{i}] workflow_install needs file = \"{}\" and no set",
                            crate::gha::WORKFLOWS
                        ),
                    ));
                }
                if !pinned_action(&w.uses)
                    || w.uses.split('@').next() != Some(INSTALL_ACTION)
                    || !w.comment.as_deref().is_none_or(tag_ok)
                {
                    e.push(v(
                        "HCS-033",
                        format!("apply[{i}] workflow_install needs {INSTALL_ACTION}@<full commit sha> and a short tag"),
                    ));
                }
                if w.tools.is_empty() || !w.tools.iter().all(|t| crate_name(t)) {
                    e.push(v(
                        "HCS-033",
                        format!(
                            "apply[{i}] workflow_install needs a non-empty list of crate names"
                        ),
                    ));
                }
                continue;
            }
            if let Some(w) = &op.workflow_env {
                if op.file != crate::gha::WORKFLOWS
                    || !op.set.is_empty()
                    || op.workflow_step.is_some()
                    || op.workflow_input.is_some()
                    || !env_name(&w.key)
                    || !plain_token(&w.value)
                {
                    e.push(v(
                        "HCS-026",
                        format!("apply[{i}] workflow_env needs file = \"{}\", a variable name and a plain value, nothing else", crate::gha::WORKFLOWS),
                    ));
                }
                continue;
            }
            if let Some(w) = &op.workflow_input {
                if op.file != crate::gha::WORKFLOWS
                    || !op.set.is_empty()
                    || op.workflow_step.is_some()
                {
                    e.push(v(
                        "HCS-025",
                        format!(
                            "apply[{i}] workflow_input needs file = \"{}\", no set, no workflow_step",
                            crate::gha::WORKFLOWS
                        ),
                    ));
                }
                if !action_name_ok(&w.uses)
                    || !plain_token(&w.key)
                    || !w.value.as_deref().is_some_and(plain_token)
                {
                    e.push(v(
                        "HCS-025",
                        format!(
                            "apply[{i}] workflow_input needs owner/repo, key and a plain value"
                        ),
                    ));
                }
                continue;
            }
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
                if !w.comment.as_deref().is_none_or(tag_ok) {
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
        // HCS-025: same for inputs (action and key), or apply could leave detect true.
        let mut detected: Vec<(&str, &str)> = self
            .detect
            .iter()
            .filter_map(|c| c.workflow_input_missing.as_ref())
            .map(|w| (w.uses.as_str(), w.key.as_str()))
            .collect();
        let mut applied: Vec<(&str, &str)> = self
            .apply
            .iter()
            .filter_map(|o| o.workflow_input.as_ref())
            .map(|w| (w.uses.as_str(), w.key.as_str()))
            .collect();
        detected.sort_unstable();
        applied.sort_unstable();
        if detected != applied {
            e.push(v(
                "HCS-025",
                "workflow_input_missing and workflow_input must name the same action and key",
            ));
        }
        let mut detected: Vec<&str> = self
            .detect
            .iter()
            .filter_map(|c| c.workflow_env_missing.as_deref())
            .collect();
        let mut applied: Vec<&str> = self
            .apply
            .iter()
            .filter_map(|o| o.workflow_env.as_ref())
            .map(|w| w.key.as_str())
            .collect();
        detected.sort_unstable();
        applied.sort_unstable();
        if detected != applied {
            e.push(v(
                "HCS-026",
                "workflow_env_missing and workflow_env must name the same variables",
            ));
        }
        // HCS-033: detect and apply list the same tools, or apply could leave detect true.
        for (i, c) in self.detect.iter().enumerate() {
            if let Some(t) = &c.workflow_cargo_install
                && (t.is_empty() || !t.iter().all(|x| crate_name(x)))
            {
                e.push(v(
                    "HCS-033",
                    format!(
                        "detect[{i}] workflow_cargo_install needs a non-empty list of crate names"
                    ),
                ));
            }
        }
        let mut detected: Vec<&str> = self
            .detect
            .iter()
            .filter_map(|c| c.workflow_cargo_install.as_ref())
            .flatten()
            .map(String::as_str)
            .collect();
        let mut applied: Vec<&str> = self
            .apply
            .iter()
            .filter_map(|o| o.workflow_install.as_ref())
            .flat_map(|w| &w.tools)
            .map(String::as_str)
            .collect();
        detected.sort_unstable();
        applied.sort_unstable();
        if detected != applied {
            e.push(v(
                "HCS-033",
                "workflow_cargo_install and workflow_install must list the same tools",
            ));
        }
        // HCS-034: detect and apply go together; the image build is the verification.
        let chef_detect = self.detect.iter().any(|c| c.dockerfile_chef.is_some());
        let chef_apply = self.apply.iter().any(|o| o.dockerfile_chef.is_some());
        if chef_detect != chef_apply {
            e.push(v(
                "HCS-034",
                "dockerfile_chef must be in both detect and apply",
            ));
        }
        if chef_apply
            && (!self.requires.iter().any(|t| t == "docker")
                || !self.verify.run.iter().any(|l| {
                    let mut t = l.split_whitespace();
                    t.next() == Some("docker") && t.next() == Some("build")
                }))
        {
            e.push(v(
                "HCS-034",
                "dockerfile_chef needs requires = [\"docker\"] and a docker build in verify",
            ));
        }
        if self.verify.run.iter().all(|c| c.trim().is_empty()) {
            e.push(v("HCS-030", "verify.run must not be empty"));
        }
        if let Some(b) = &self.bench {
            // `ci` is measured on real CI runners: no env reproduces a workflow change (HCS-043).
            let ci_only = !b.scenarios.is_empty() && b.scenarios.iter().all(|s| *s == Scenario::Ci);
            if b.scenarios.is_empty() || (b.env.is_empty() && b.config.is_empty() && !ci_only) {
                e.push(v(
                    "HCS-040",
                    "bench needs scenarios, and env or config unless all scenarios are ci",
                ));
            }
            for (k, val) in &b.config {
                // Only profile settings: `build.rustc-wrapper` and the like could run any program.
                if !k.starts_with("profile.")
                    || key_path(k).is_none()
                    || toml_literal(val).is_none()
                {
                    e.push(v(
                        "HCS-040",
                        format!("bench.config `{k}`: only profile.* key paths with scalar values"),
                    ));
                }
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
    fn tradeoffs_are_known_distinct_codes_hcs008() {
        // The sample with its own `tradeoffs` line replaced.
        let with = |codes: &str| {
            let own: String = SAMPLE
                .lines()
                .filter(|l| !l.starts_with("tradeoffs ="))
                .map(|l| format!("{l}\n"))
                .collect();
            own.replacen(
                "[[detect]]",
                &format!("tradeoffs = {codes}\n\n[[detect]]"),
                1,
            )
        };
        let all = r#"["no-debugger-variables", "no-backtrace-lines", "no-dependency-debuginfo"]"#;
        let r: Recipe = toml::from_str(&with(all)).unwrap();
        assert_eq!(r.tradeoffs.len(), 3);
        assert!(r.tradeoffs.iter().all(|t| !t.text().is_empty()));
        assert!(
            r.validate("rust-dev-debuginfo-reduce", &official())
                .is_empty()
        );
        // Free text is refused: only the engine's codes parse.
        assert!(toml::from_str::<Recipe>(&with(r#"["slower debugging"]"#)).is_err());
        let r: Recipe =
            toml::from_str(&with(r#"["no-backtrace-lines", "no-backtrace-lines"]"#)).unwrap();
        let rules: Vec<_> = r
            .validate("rust-dev-debuginfo-reduce", &official())
            .into_iter()
            .map(|v| v.rule)
            .collect();
        assert_eq!(rules, ["HCS-008"]);
        assert_eq!(sample().tradeoffs, [Tradeoff::DebuggerVariables]);
    }

    #[test]
    fn star_segment_only_after_package_hcs022() {
        assert!(key_path("profile.dev.package.*.debug").is_some());
        for bad in [
            "profile.dev.*.debug",
            "*.debug",
            "profile.dev.package.*",
            "profile.dev.package.**.debug",
        ] {
            assert!(key_path(bad).is_none(), "{bad}");
        }
        assert_eq!(
            cargo_key("profile.dev.package.*.debug"),
            "profile.dev.package.\"*\".debug"
        );
    }

    #[test]
    fn bench_config_is_profile_scalars_only_hcs040() {
        let rules = |r: &Recipe| {
            r.validate("rust-dev-debuginfo-reduce", &official())
                .into_iter()
                .map(|v| v.rule)
                .collect::<Vec<_>>()
        };
        let mut r = sample();
        let b = r.bench.as_mut().unwrap();
        b.env.clear();
        b.config.insert(
            "profile.dev.package.*.debug".into(),
            toml::Value::Boolean(false),
        );
        assert!(rules(&r).is_empty());
        assert_eq!(
            r.bench.as_ref().unwrap().cargo_config_args(),
            ["--config", "profile.dev.package.\"*\".debug=false"]
        );
        // A wrapper would run any program: refused. So are non-scalar values and an empty bench.
        for (k, val) in [
            ("build.rustc-wrapper", toml::Value::String("sh".into())),
            ("profile.dev.debug", toml::Value::Array(vec![])),
        ] {
            let mut r = sample();
            r.bench.as_mut().unwrap().config.insert(k.into(), val);
            assert_eq!(rules(&r), ["HCS-040"], "{k}");
        }
        let mut r = sample();
        r.bench.as_mut().unwrap().env.clear();
        assert_eq!(rules(&r), ["HCS-040"]);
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

    #[test]
    fn workflow_inputs_are_plain_and_matched_hcs025_hcs020_hcs005() {
        // A Rust workflow_input recipe, inline: the op is generic, no catalog recipe uses it today.
        let text = r#"schema = 2
id = "rust-ci-cache-on-failure"
title = "Keep the rust-cache cache when a CI job fails"
kind = "compilation"
applies = { tool = "cargo", rustc = "*", os = ["linux"] }

[[detect]]
exists_any = ["Cargo.lock", "Cargo.toml"]

[[detect]]
workflow_input_missing = { uses = "Swatinem/rust-cache", key = "cache-on-failure" }

[[apply]]
file = ".github/workflows"
workflow_input = { uses = "Swatinem/rust-cache", key = "cache-on-failure", value = "true" }

[verify]
run = ["cargo build --offline"]

[bench]
env = {}
scenarios = ["ci"]

[[source]]
url = "https://github.com/Swatinem/rust-cache"
quote = "cache-on-failure"
"#;
        let off = vec!["https://github.com/Swatinem/rust-cache".to_string()];
        let rules = |r: &Recipe| {
            r.validate("rust-ci-cache-on-failure", &off)
                .into_iter()
                .map(|v| v.rule)
                .collect::<Vec<_>>()
        };
        let ok: Recipe = toml::from_str(text).unwrap();
        assert_eq!(rules(&ok), Vec::<&str>::new());
        let input = |r: &mut Recipe| r.apply[0].workflow_input.as_mut().unwrap().clone();
        for bad in ["true\n  evil: 1", "'true'", "{a: 1}", "", "-true"] {
            let mut r = ok.clone();
            let mut w = input(&mut r);
            w.value = Some(bad.into());
            r.apply[0].workflow_input = Some(w);
            assert_eq!(rules(&r), ["HCS-025"], "{bad:?}");
        }
        let mut r = ok.clone();
        let mut w = input(&mut r);
        w.key = "shared-key".into();
        r.apply[0].workflow_input = Some(w);
        assert!(
            rules(&r).contains(&"HCS-025"),
            "detect and apply keys differ"
        );
        for bad in ["../secret", "/etc/passwd", "a/./b", ""] {
            let mut r = ok.clone();
            r.detect[0].exists_any = Some(vec![bad.into()]);
            assert_eq!(rules(&r), ["HCS-020"], "{bad:?}");
        }
        let mut r = ok.clone();
        r.applies.tool = "make".into();
        assert_eq!(rules(&r), ["HCS-005"]);
    }

    #[test]
    fn applies_lists_known_systems_and_a_rustc_minimum_hcs006_hcs007() {
        let rules = |r: &Recipe| {
            r.validate("rust-dev-debuginfo-reduce", &official())
                .into_iter()
                .map(|v| v.rule)
                .collect::<Vec<_>>()
        };
        let ok = sample();
        for (os, want) in [
            (vec!["linux"], vec![]),
            (vec![], vec!["HCS-006"]),
            (vec!["linux", "linux"], vec!["HCS-006"]),
            (vec!["freebsd"], vec!["HCS-006"]),
        ] {
            let mut r = ok.clone();
            r.applies.os = os.iter().map(|x| x.to_string()).collect();
            assert_eq!(rules(&r), want, "{os:?}");
        }
        for (rustc, valid) in [
            ("*", true),
            (">=1.71", true),
            (">=1.71.1", true),
            ("1.71", false),
            (">=1.x", false),
            ("<2", false),
        ] {
            let mut r = ok.clone();
            r.applies.rustc = rustc.into();
            assert_eq!(rules(&r).is_empty(), valid, "{rustc}");
        }
    }

    #[test]
    fn a_recipe_is_offered_only_where_proven_and_to_a_recent_enough_rustc_hcs006_hcs007() {
        assert_eq!(parse_version("1.80"), Some((1, 80, 0)));
        assert_eq!(parse_version("1.92.1 (abc 2026-11-01)"), Some((1, 92, 1)));
        assert_eq!(
            parse_version("1.80.0-x86_64-unknown-linux-gnu"),
            Some((1, 80, 0))
        );
        assert_eq!(parse_version("stable"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        let mut r = sample();
        r.applies.os = vec!["linux".into()];
        r.applies.rustc = ">=1.71".into();
        assert!(
            r.not_offered("macos", Some((1, 90, 0)))
                .unwrap()
                .contains("HCS-006")
        );
        assert!(
            r.not_offered("linux", Some((1, 70, 9)))
                .unwrap()
                .contains("HCS-007")
        );
        assert!(r.not_offered("linux", None).unwrap().contains("not found"));
        assert_eq!(r.not_offered("linux", Some((1, 71, 0))), None);
        r.applies.rustc = "*".into();
        assert_eq!(r.not_offered("linux", None), None);

        // A pinned toolchain decides, in the project dir or a parent; a channel name asks rustc.
        let d = std::env::temp_dir().join(format!("hopla-rustc-{}", std::process::id()));
        let sub = d.join("crates/app");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            d.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.75.0\"\n",
        )
        .unwrap();
        assert_eq!(project_rustc(&sub), Some((1, 75, 0)));
        std::fs::write(sub.join("rust-toolchain"), "1.80\n").unwrap();
        assert_eq!(project_rustc(&sub), Some((1, 80, 0)));
        std::fs::write(sub.join("rust-toolchain"), "stable\n").unwrap();
        assert_eq!(project_rustc(&sub), default_rustc());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn workflow_env_and_exclusions_are_checked_hcs026_hcs027() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalog/recipes/rust-ci-sccache.toml"
        ))
        .unwrap();
        let off = vec![
            "https://github.com/mozilla-actions/sccache-action".to_string(),
            "https://github.com/mozilla/sccache".to_string(),
        ];
        let rules = |r: &Recipe| {
            r.validate("rust-ci-sccache", &off)
                .into_iter()
                .map(|v| v.rule)
                .collect::<Vec<_>>()
        };
        let ok: Recipe = toml::from_str(&text).unwrap();
        assert_eq!(rules(&ok), Vec::<&str>::new());
        for (k, val) in [
            ("rustc_wrapper", "sccache"),
            ("RUSTC_WRAPPER", "a b"),
            ("RUSTC_WRAPPER", "\"x\""),
        ] {
            let mut r = ok.clone();
            r.apply[2].workflow_env = Some(WorkflowEnv {
                key: k.into(),
                value: val.into(),
            });
            assert!(rules(&r).contains(&"HCS-026"), "{k}={val}");
        }
        let mut r = ok.clone();
        r.detect
            .retain(|c| c.workflow_env_missing.as_deref() != Some("RUSTC_WRAPPER"));
        assert_eq!(rules(&r), ["HCS-026"], "detect and apply variables differ");
        let mut r = ok.clone();
        r.detect[1].workflow_without = Some("rust-cache".into());
        assert_eq!(rules(&r), ["HCS-027"]);
    }

    #[test]
    fn workflow_install_is_pinned_to_install_action_and_matches_detect_hcs033() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalog/recipes/rust-ci-install-action.toml"
        ))
        .unwrap();
        let off = vec!["https://github.com/taiki-e/install-action".to_string()];
        let rules = |r: &Recipe| {
            r.validate("rust-ci-install-action", &off)
                .into_iter()
                .map(|v| v.rule)
                .collect::<Vec<_>>()
        };
        let ok: Recipe = toml::from_str(&text).unwrap();
        assert_eq!(rules(&ok), Vec::<&str>::new());
        let edit = |f: &dyn Fn(&mut WorkflowInstall)| {
            let mut r = ok.clone();
            f(r.apply[0].workflow_install.as_mut().unwrap());
            rules(&r)
        };
        // Unpinned, another action, a bad tag, no tools, a tool that is not a crate name.
        assert!(edit(&|w| w.uses = "taiki-e/install-action@v2".into()).contains(&"HCS-033"));
        assert!(
            edit(
                &|w| w.uses = "evil/install-action@8ec25d6ca4de8cb6c8261af8377a9b9bab4fa112".into()
            )
            .contains(&"HCS-033")
        );
        assert!(edit(&|w| w.comment = Some("v2 ; rm".into())).contains(&"HCS-033"));
        assert!(edit(&|w| w.tools.clear()).contains(&"HCS-033"));
        assert!(edit(&|w| w.tools[0] = "--git".into()).contains(&"HCS-033"));
        // Detect and apply must list the same tools.
        let mut r = ok.clone();
        r.detect[0].workflow_cargo_install.as_mut().unwrap().pop();
        assert_eq!(rules(&r), ["HCS-033"]);
        // One workflow operation per apply entry.
        let mut r = ok.clone();
        r.apply[0].workflow_env = Some(WorkflowEnv {
            key: "X".into(),
            value: "1".into(),
        });
        assert!(rules(&r).contains(&"HCS-021"));
    }

    #[test]
    fn dockerfile_chef_needs_an_exact_version_docker_and_a_matching_detect_hcs034() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalog/recipes/rust-docker-cargo-chef.toml"
        ))
        .unwrap();
        let off = vec!["https://github.com/LukeMathWalker/cargo-chef".to_string()];
        let rules = |r: &Recipe| {
            r.validate("rust-docker-cargo-chef", &off)
                .into_iter()
                .map(|v| v.rule)
                .collect::<Vec<_>>()
        };
        let ok: Recipe = toml::from_str(&text).unwrap();
        assert_eq!(rules(&ok), Vec::<&str>::new());
        for bad in ["0.1", "^0.1.78", "0.1.78; rm -rf /", "latest"] {
            let mut r = ok.clone();
            r.apply[0].dockerfile_chef.as_mut().unwrap().version = bad.into();
            assert_eq!(rules(&r), ["HCS-034"], "{bad}");
        }
        // Another file, an extra set, no docker, no image build, detect without apply.
        let mut r = ok.clone();
        r.apply[0].file = "Cargo.toml".into();
        assert_eq!(rules(&r), ["HCS-034"]);
        let mut r = ok.clone();
        r.apply[0].set.insert("x".into(), toml::Value::Integer(1));
        assert_eq!(rules(&r), ["HCS-034"]);
        let mut r = ok.clone();
        r.requires.clear();
        assert_eq!(rules(&r), ["HCS-034"]);
        let mut r = ok.clone();
        r.verify.run = vec!["cargo build --offline".into()];
        assert_eq!(rules(&r), ["HCS-034"]);
        let mut r = ok.clone();
        r.detect[0].dockerfile_chef = Some(false);
        assert_eq!(rules(&r), ["HCS-034"]);
        let mut r = ok.clone();
        r.apply[0].dockerfile_chef = None;
        r.apply[0].file = "Cargo.toml".into();
        r.apply[0]
            .set
            .insert("profile.dev.debug".into(), toml::Value::Integer(0));
        assert_eq!(rules(&r), ["HCS-034"]);
    }
}
