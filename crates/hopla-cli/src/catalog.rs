//! Catalog loading, integrity index (HCS-061) and search.

use crate::evidence::{self, Assessment};
use crate::recipe::{Recipe, Violation, v};
use anyhow::{Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Entry {
    pub path: PathBuf,
    pub sha256: String,
    pub recipe: Recipe,
    pub violations: Vec<Violation>,
}

pub struct Catalog {
    pub root: PathBuf,
    pub entries: Vec<Entry>,
    /// Files that are not even parseable (HCS-002).
    pub broken: Vec<(PathBuf, Violation)>,
    /// `name@tag` -> tool (`cargo` when absent).
    pub reference_projects: BTreeMap<String, String>,
    /// HCS-010 source prefixes.
    pub official: Vec<String>,
}

pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .collect();
    v.sort();
    v
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

impl Catalog {
    pub fn load(root: &Path) -> Result<Self> {
        let official: toml::Table = fs::read_to_string(root.join("official-sources.toml"))
            .context("catalog/official-sources.toml")?
            .parse()?;
        let official: Vec<String> = official
            .get("prefixes")
            .and_then(|p| p.as_array())
            .context("official-sources.toml: `prefixes` array")?
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        let refs: serde_json::Value = serde_json::from_slice(
            &fs::read(root.join("benchmarks/reference-projects.json"))
                .context("reference-projects.json")?,
        )?;
        let reference_projects = refs["projects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let key = format!("{}@{}", p["name"].as_str()?, p["tag"].as_str()?);
                Some((key, p["tool"].as_str().unwrap_or("cargo").to_string()))
            })
            .collect();

        let mut entries = Vec::new();
        let mut broken = Vec::new();
        let mut ids = BTreeSet::new();
        for path in files(&root.join("recipes"), "toml") {
            let bytes = fs::read(&path)?;
            let text = String::from_utf8_lossy(&bytes);
            match toml::from_str::<Recipe>(&text) {
                Err(e) => broken.push((path, v("HCS-002", e.to_string()))),
                Ok(recipe) => {
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default()
                        .to_string();
                    let mut violations = recipe.validate(&stem, &official);
                    if !ids.insert(recipe.id.clone()) {
                        violations.push(v("HCS-001", format!("duplicate id {}", recipe.id)));
                    }
                    entries.push(Entry {
                        sha256: sha256(&bytes),
                        path,
                        recipe,
                        violations,
                    });
                }
            }
        }
        Ok(Catalog {
            root: root.to_path_buf(),
            entries,
            broken,
            reference_projects,
            official,
        })
    }

    pub fn evidence_dir(&self, id: &str) -> PathBuf {
        self.root.join("evidence").join(id)
    }

    pub fn assess(&self, e: &Entry, today: &str) -> Assessment {
        evidence::assess(
            &e.recipe,
            &e.sha256,
            e.violations.clone(),
            &self.evidence_dir(&e.recipe.id),
            &self.reference_projects,
            today,
        )
    }

    /// HCS-052: the review block that stops the recipe, if one holds (not set aside by HCS-053).
    pub fn block(&self, e: &Entry, today: &str) -> Option<Violation> {
        self.assess(e, today)
            .blockers
            .into_iter()
            .find(|b| b.rule == "HCS-052")
    }

    pub fn get(&self, id: &str) -> Result<&Entry> {
        self.entries
            .iter()
            .find(|e| e.recipe.id == id)
            .with_context(|| format!("unknown recipe: {id}"))
    }

    /// HCS-061: sha256 of every recipe and evidence file. Status is not stored (it depends on today's date).
    pub fn index_json(&self) -> Result<String> {
        #[derive(Serialize)]
        struct File {
            path: String,
            sha256: String,
        }
        #[derive(Serialize)]
        struct Item<'a> {
            id: &'a str,
            title: &'a str,
            kind: crate::recipe::Kind,
            recipe: File,
            evidence: Vec<File>,
        }
        let rel = |p: &Path| {
            p.strip_prefix(&self.root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/")
        };
        let mut items = Vec::new();
        for e in &self.entries {
            let mut ev = Vec::new();
            walk_files(&self.evidence_dir(&e.recipe.id), &mut ev);
            let evidence = ev
                .iter()
                .map(|p| {
                    Ok(File {
                        path: rel(p),
                        sha256: sha256(&fs::read(p)?),
                    })
                })
                .collect::<Result<_>>()?;
            items.push(Item {
                id: &e.recipe.id,
                title: &e.recipe.title,
                kind: e.recipe.kind,
                recipe: File {
                    path: rel(&e.path),
                    sha256: e.sha256.clone(),
                },
                evidence,
            });
        }
        Ok(serde_json::to_string_pretty(&items)? + "\n")
    }

    /// Word search over id, title and kind; strong enough for hundreds of recipes.
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut hits: Vec<(usize, &Entry)> = self
            .entries
            .iter()
            .filter_map(|e| {
                let hay = format!("{} {} {:?}", e.recipe.id, e.recipe.title, e.recipe.kind)
                    .to_lowercase();
                let score = terms.iter().filter(|t| hay.contains(t.as_str())).count();
                (terms.is_empty() || score > 0).then_some((score, e))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.recipe.id.cmp(&b.1.recipe.id)));
        hits.into_iter().map(|(_, e)| e).collect()
    }
}
