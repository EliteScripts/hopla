//! Audit report for a project: findings plus every catalog recipe whose `detect` holds,
//! each with its computed status and its best valid measurement (HCS-040/041). Never an estimate.

use crate::audit::Report;
use crate::catalog::Catalog;
use crate::evidence::bench_problems;
use crate::ops;
use anyhow::Result;
use std::fs;
use std::path::Path;

pub struct Applicable {
    pub id: String,
    pub title: String,
    pub status: String,
    /// "−50.5 % (ripgrep@16.0.0, cold)": best significant improvement among valid evidence.
    pub best: Option<String>,
    /// What the change costs besides build time (HCS-008), in the engine's words.
    pub costs: Vec<&'static str>,
}

pub fn applicable(cat: &Catalog, root: &Path, today: &str) -> Result<Vec<Applicable>> {
    let env = |k: &str| std::env::var(k).ok();
    let rustc = crate::recipe::project_rustc(root);
    let mut out = Vec::new();
    for e in &cat.entries {
        let r = &e.recipe;
        if !crate::recipe::manifests(&r.applies.tool)
            .iter()
            .any(|m| root.join(m).is_file())
            || r.not_offered(std::env::consts::OS, rustc).is_some()
            || !ops::detect(root, &r.detect, &env)?
        {
            continue;
        }
        out.push(Applicable {
            id: r.id.clone(),
            title: r.title.clone(),
            status: format!("{:?}", cat.assess(e, today).status).to_lowercase(),
            best: best_gain(cat, r),
            costs: r.tradeoffs.iter().map(|t| t.text()).collect(),
        });
    }
    Ok(out)
}

/// Best significant improvement among a recipe's valid bench evidence, with how many
/// measurements exist and how many are valid and significant (HCS-040/041).
pub struct Gain {
    pub pct: f64,
    pub project: String,
    pub scenario: String,
    pub proven: usize,
    pub measured: usize,
}

impl Gain {
    /// "-50.5 % (ripgrep@16.0.0, cold); significant in 1 of 4 measurements".
    pub fn label(&self) -> String {
        let l = format!("{:+.1} % ({}, {})", self.pct, self.project, self.scenario);
        // The best figure alone overclaims when most measurements show no gain: say how many did.
        if self.measured > 1 {
            format!(
                "{l}; significant in {} of {} measurements",
                self.proven, self.measured
            )
        } else {
            l
        }
    }
}

pub fn best(cat: &Catalog, r: &crate::recipe::Recipe) -> Option<Gain> {
    let mut best: Option<Gain> = None;
    let (mut measured, mut proven) = (0, 0);
    let dir = cat.root.join("evidence").join(&r.id).join("bench");
    for f in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let Ok(text) = fs::read_to_string(f.path()) else {
            continue;
        };
        let Ok(b) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        measured += 1;
        if !bench_problems(r, &b, &cat.reference_projects).is_empty() {
            continue;
        }
        proven += 1;
        let pct = b["comparison"]["recipe_vs_base"]["delta_pct"]
            .as_f64()
            .unwrap_or(0.0);
        if best.as_ref().is_none_or(|g| pct < g.pct) {
            let bm = &b["variants"]["recipe"]["benchmark"];
            let s = |k: &str| bm[k].as_str().unwrap_or("?").to_string();
            best = Some(Gain {
                pct,
                project: s("project"),
                scenario: s("scenario"),
                proven: 0,
                measured: 0,
            });
        }
    }
    best.map(|g| Gain {
        proven,
        measured,
        ..g
    })
}

pub fn best_gain(cat: &Catalog, r: &crate::recipe::Recipe) -> Option<String> {
    best(cat, r).map(|g| g.label())
}

/// Markdown report, to hand to the project's owner.
pub fn markdown(r: &Report, apps: &[Applicable], catalog_note: &str) -> String {
    let mut s = format!("# HOPLA audit: {}\n\n", r.project);
    s += &format!("- rustc: {}\n", r.rustc.as_deref().unwrap_or("not found"));
    if let Some(b) = r.target_size_bytes {
        s += &format!(
            "- target/ size: {:.1} GiB (measured)\n",
            b as f64 / 1024f64.powi(3)
        );
    }
    s += &format!("- catalog: {catalog_note}\n\n## Recipes that apply\n\n");
    if apps.is_empty() {
        s += "None: no catalog recipe applies to this project.\n";
    } else {
        s += "| Recipe | Status | Best measured gain | Cost |\n|---|---|---|---|\n";
        for a in apps {
            s += &format!(
                "| `{}` {} | {} | {} | {} |\n",
                a.id,
                a.title,
                a.status,
                a.best.as_deref().unwrap_or("not measured"),
                if a.costs.is_empty() {
                    "none declared".to_string()
                } else {
                    a.costs.join("; ")
                }
            );
        }
        s += "\nGains are medians of interleaved A/B runs on public reference projects, kept only if the 95 % \
interval excludes zero. Your gain depends on your project: measure it after `hopla apply`.\n";
    }
    s += "\n## Findings\n\n";
    for f in &r.findings {
        s += &format!("- **{}**: {}\n", f.title, f.evidence);
    }
    s += "\nApply: `hopla apply <recipe>` (dry run), then `--yes` (writes, then builds and tests; undone on failure). Undo: `hopla rollback <recipe>`.\n";
    s
}
