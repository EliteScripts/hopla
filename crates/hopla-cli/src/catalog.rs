//! Chargement, validation, indexation et recherche dans le catalogue local.

use crate::recipe::{Recipe, Status};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Fichier rejeté et ses erreurs.
pub type Invalid = (PathBuf, Vec<String>);

pub struct Loaded {
    pub path: PathBuf,
    pub sha256: String,
    pub recipe: Recipe,
}

/// Entrée compacte de l'index : ce que la recherche et le MCP renvoient
/// avant de charger une recette complète (économie de contexte).
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct IndexEntry {
    pub id: String,
    pub title: String,
    pub category: crate::recipe::Category,
    pub language: String,
    pub tags: Vec<String>,
    pub status: Status,
    pub confidence: crate::recipe::Confidence,
    pub path: String,
    pub sha256: String,
}

fn recipe_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("lecture de {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    Ok(files)
}

/// Charge toutes les recettes ; renvoie aussi les erreurs par fichier.
pub fn load(dir: &Path) -> Result<(Vec<Loaded>, Vec<Invalid>)> {
    let mut ok = Vec::new();
    let mut bad = Vec::new();
    let mut ids = BTreeSet::new();
    for path in recipe_files(dir)? {
        let bytes = fs::read(&path)?;
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        let recipe: Recipe = match serde_json::from_slice(&bytes) {
            Ok(r) => r,
            Err(err) => {
                bad.push((path, vec![format!("JSON non conforme : {err}")]));
                continue;
            }
        };
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let mut errors = recipe.validate(stem);
        if !ids.insert(recipe.id.clone()) {
            errors.push(format!("id dupliqué : {}", recipe.id));
        }
        if errors.is_empty() {
            ok.push(Loaded {
                path,
                sha256,
                recipe,
            });
        } else {
            bad.push((path, errors));
        }
    }
    Ok((ok, bad))
}

pub fn build_index(loaded: &[Loaded], root: &Path) -> Vec<IndexEntry> {
    loaded
        .iter()
        .map(|l| IndexEntry {
            id: l.recipe.id.clone(),
            title: l.recipe.title.clone(),
            category: l.recipe.category,
            language: l.recipe.language.clone(),
            tags: l.recipe.tags.clone(),
            status: l.recipe.status,
            confidence: l.recipe.confidence,
            path: l
                .path
                .strip_prefix(root)
                .unwrap_or(&l.path)
                .to_string_lossy()
                .replace('\\', "/"),
            sha256: l.sha256.clone(),
        })
        .collect()
}

pub fn index_json(entries: &[IndexEntry]) -> Result<String> {
    Ok(serde_json::to_string_pretty(entries)? + "\n")
}

/// Score simple par mots : suffisant tant que le catalogue reste petit.
/// Une recherche plein texte (tantivy, SQLite FTS5) ne se justifiera qu'au-delà.
pub fn search<'a>(
    loaded: &'a [Loaded],
    query: &str,
    language: Option<&str>,
    include_all: bool,
) -> Vec<(u32, &'a Recipe)> {
    let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    let mut hits: Vec<(u32, &Recipe)> = loaded
        .iter()
        .map(|l| &l.recipe)
        .filter(|r| language.is_none_or(|lang| r.language.eq_ignore_ascii_case(lang)))
        .filter(|r| include_all || !matches!(r.status, Status::Deprecated | Status::Rejected))
        .filter_map(|r| {
            if terms.is_empty() {
                return Some((0, r));
            }
            let strong = format!("{} {} {}", r.id, r.title, r.tags.join(" ")).to_lowercase();
            let weak = format!("{} {} {}", r.description, r.problem, r.solution).to_lowercase();
            let score: u32 = terms
                .iter()
                .map(|t| {
                    if strong.contains(t.as_str()) {
                        3
                    } else if weak.contains(t.as_str()) {
                        1
                    } else {
                        0
                    }
                })
                .sum();
            (score > 0).then_some((score, r))
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
    hits
}

pub fn get<'a>(loaded: &'a [Loaded], id: &str) -> Result<&'a Recipe> {
    match loaded.iter().find(|l| l.recipe.id == id) {
        Some(l) => Ok(&l.recipe),
        None => bail!("recette inconnue : {id}"),
    }
}
