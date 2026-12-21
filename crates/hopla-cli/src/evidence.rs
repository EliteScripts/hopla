//! Evidence files and computed status (SPEC.md §8). Status is never declared by a recipe.

use crate::recipe::{Recipe, Violation, v};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub const SOURCE_MAX_AGE_DAYS: i64 = 35; // HCS-012
pub const MIN_BENCH_RUNS: u64 = 5; // HCS-040
pub const MIN_REVIEW_VENDORS: usize = 2; // HCS-050

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Invalid,
    Draft,
    Sourced,
    Tested,
    Verified,
    Deprecated,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceCheck {
    pub url: String,
    pub found: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourcesEvidence {
    pub recipe_sha256: String,
    pub checked: String,
    pub results: Vec<SourceCheck>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerifyResult {
    Pass,
    Fail,
    Skipped,
    NotRun,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureResult {
    pub fixture: String,
    pub detected: bool,
    pub apply_clears_detect: bool,
    pub idempotent: bool,
    pub rollback_identical: bool,
    pub verify: VerifyResult,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundtripEvidence {
    pub recipe_sha256: String,
    pub checked: String,
    pub hopla_version: String,
    pub fixtures: Vec<FixtureResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Block,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub recipe_sha256: String,
    /// `human:<login>` or `model:<vendor>/<model-id>`.
    pub reviewer: String,
    pub vendor: String,
    pub verdict: Verdict,
    pub date: String,
    pub findings: Vec<String>,
    /// Where a `community` review was filed: its GitHub issue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Days since 1970-01-01 for a `YYYY-MM-DD` date (H. Hinnant's algorithm).
pub fn days(date: &str) -> Option<i64> {
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (
        date[..4].parse().ok()?,
        date[5..7].parse().ok()?,
        date[8..].parse().ok()?,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn today() -> String {
    let z = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64 / 86400)
        .unwrap_or(0)
        + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, String> {
    match fs::read(path) {
        Err(_) => Ok(None),
        Ok(b) => serde_json::from_slice(&b)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
    }
}

fn json_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    v.sort();
    v
}

/// Checks one bench.py output against HCS-040/041. Returns the reasons it does not count.
pub fn bench_problems(
    r: &Recipe,
    b: &serde_json::Value,
    reference_projects: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut p = Vec::new();
    let Some(spec) = &r.bench else {
        return vec!["recipe has no [bench]".into()];
    };
    let var = |n: &str| &b["variants"][n];
    if var("base").is_null() || var("recipe").is_null() {
        p.push("variants `base` and `recipe` required".into());
    }
    let env: std::collections::BTreeMap<String, String> =
        serde_json::from_value(var("recipe")["env"].clone()).unwrap_or_default();
    if env != spec.env {
        p.push("variant `recipe` env differs from recipe bench.env".into());
    }
    let config = |n: &str| -> std::collections::BTreeMap<String, String> {
        serde_json::from_value(var(n)["config"].clone()).unwrap_or_default()
    };
    if config("recipe") != spec.config_literals() || !config("base").is_empty() {
        p.push("variant config differs from recipe bench.config (base must have none)".into());
    }
    for n in ["base", "recipe"] {
        if var(n)["benchmark"]["runs"].as_u64().unwrap_or(0) < MIN_BENCH_RUNS {
            p.push(format!("`{n}`: fewer than {MIN_BENCH_RUNS} runs"));
        }
    }
    let fp = &b["fingerprint"];
    if fp["interleaved"] != true {
        p.push("runs not interleaved".into());
    }
    if fp["isolated"] != true {
        p.push("HCS-041: not run in an isolated container".into());
    }
    let project = var("recipe")["benchmark"]["project"].as_str().unwrap_or("");
    match reference_projects.get(project) {
        None => p.push(format!("`{project}` is not a reference project")),
        Some(tool) if *tool != r.applies.tool => p.push(format!(
            "`{project}` is a {tool} project, the recipe targets {}",
            r.applies.tool
        )),
        Some(_) => {}
    }
    let c = &b["comparison"]["recipe_vs_base"];
    if c["significant"] != true || c["delta_median_s"].as_f64().unwrap_or(0.0) >= 0.0 {
        p.push("no significant improvement (95% CI includes 0 or slower)".into());
    }
    p
}

pub struct Assessment {
    pub status: Status,
    /// Why the recipe does not reach the next status.
    pub blockers: Vec<Violation>,
}

pub fn assess(
    r: &Recipe,
    recipe_sha: &str,
    static_errors: Vec<Violation>,
    evidence_dir: &Path,
    reference_projects: &BTreeMap<String, String>,
    today: &str,
) -> Assessment {
    if !static_errors.is_empty() {
        return Assessment {
            status: Status::Invalid,
            blockers: static_errors,
        };
    }
    if let Some(reason) = &r.deprecated {
        return Assessment {
            status: Status::Deprecated,
            blockers: vec![v("HCS-060", format!("deprecated: {reason}"))],
        };
    }
    let stop = |status, b: Vec<Violation>| Assessment {
        status,
        blockers: b,
    };

    // Draft -> Sourced (HCS-011/012)
    let src: Option<SourcesEvidence> = match read_json(&evidence_dir.join("sources.json")) {
        Ok(s) => s,
        Err(e) => return stop(Status::Draft, vec![v("HCS-060", e)]),
    };
    let Some(src) = src else {
        return stop(
            Status::Draft,
            vec![v(
                "HCS-011",
                "no sources evidence: run `hopla catalog check-sources --write`",
            )],
        );
    };
    let mut b = Vec::new();
    if src.recipe_sha256 != recipe_sha {
        b.push(v(
            "HCS-012",
            "sources evidence is for another recipe version",
        ));
    }
    match (days(&src.checked), days(today)) {
        (Some(c), Some(t)) if t - c <= SOURCE_MAX_AGE_DAYS => {}
        _ => b.push(v(
            "HCS-012",
            format!(
                "sources checked {} (max age {SOURCE_MAX_AGE_DAYS} days)",
                src.checked
            ),
        )),
    }
    // Results are positional (same recipe hash, same order): several quotes may share one URL.
    if src.results.len() != r.source.len() {
        b.push(v("HCS-011", "sources evidence does not cover every source"));
    }
    for (s, x) in r.source.iter().zip(&src.results) {
        if x.url != s.url || !x.found {
            b.push(v("HCS-011", format!("quote not confirmed on {}", s.url)));
        }
    }
    if !b.is_empty() {
        return stop(Status::Draft, b);
    }

    // Sourced -> Tested (HCS-023/030)
    let rt: Option<RoundtripEvidence> = match read_json(&evidence_dir.join("roundtrip.json")) {
        Ok(x) => x,
        Err(e) => return stop(Status::Sourced, vec![v("HCS-060", e)]),
    };
    let Some(rt) = rt else {
        return stop(
            Status::Sourced,
            vec![v(
                "HCS-023",
                "no roundtrip evidence: run `hopla catalog check-apply --build`",
            )],
        );
    };
    if rt.recipe_sha256 != recipe_sha {
        b.push(v(
            "HCS-023",
            "roundtrip evidence is for another recipe version",
        ));
    }
    let hits: Vec<&FixtureResult> = rt.fixtures.iter().filter(|f| f.detected).collect();
    if hits.is_empty() {
        b.push(v("HCS-023", "detect matched no fixture"));
    }
    for f in &hits {
        if !(f.apply_clears_detect && f.idempotent && f.rollback_identical) {
            b.push(v(
                "HCS-023",
                format!("roundtrip failed on fixture `{}`", f.fixture),
            ));
        }
        if f.verify != VerifyResult::Pass {
            b.push(v(
                "HCS-030",
                format!("verify {:?} on fixture `{}`", f.verify, f.fixture).to_lowercase(),
            ));
        }
    }
    if !b.is_empty() {
        return stop(Status::Sourced, b);
    }

    // Tested -> Verified (HCS-040/041/050)
    let benches: Vec<serde_json::Value> = json_files(&evidence_dir.join("bench"))
        .iter()
        .filter_map(|p| {
            fs::read(p)
                .ok()
                .and_then(|x| serde_json::from_slice(&x).ok())
        })
        .collect();
    if !benches
        .iter()
        .any(|x| bench_problems(r, x, reference_projects).is_empty())
    {
        let detail = benches
            .first()
            .map(|x| bench_problems(r, x, reference_projects).join("; "))
            .unwrap_or_else(|| "no bench evidence".into());
        b.push(v("HCS-040", detail));
    }
    let reviews: Vec<Review> = json_files(&evidence_dir.join("reviews"))
        .iter()
        .filter_map(|p| read_json(p).ok().flatten())
        .filter(|x: &Review| x.recipe_sha256 == recipe_sha)
        .collect();
    if let Some(blk) = reviews.iter().find(|x| x.verdict == Verdict::Block) {
        b.push(v("HCS-052", format!("blocked by {}", blk.reviewer)));
    }
    let vendors: BTreeSet<&str> = reviews
        .iter()
        .filter(|x| x.verdict == Verdict::Pass)
        .map(|x| x.vendor.as_str())
        .collect();
    if vendors.len() < MIN_REVIEW_VENDORS {
        b.push(v(
            "HCS-050",
            format!(
                "{} passing review vendor(s), need {MIN_REVIEW_VENDORS}",
                vendors.len()
            ),
        ));
    }
    if !b.is_empty() {
        return stop(Status::Tested, b);
    }
    stop(Status::Verified, vec![])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_roundtrip() {
        assert_eq!(days("1970-01-01"), Some(0));
        assert_eq!(
            days("2026-12-19").unwrap() - days("2026-11-14").unwrap(),
            35
        );
        assert_eq!(days("2024-03-01").unwrap() - days("2024-02-28").unwrap(), 2); // leap year
        assert_eq!(days("2026-13-01"), None);
        let t = today();
        assert!(days(&t).is_some(), "{t}");
    }
}
