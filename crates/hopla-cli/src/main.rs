//! HOPLA — moteur local : audit de compilation et catalogue de recettes.

mod audit;
mod catalog;
mod recipe;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "hopla",
    version,
    about = "Audit local de compilation Rust et catalogue de recettes vérifiées"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Audite un projet Cargo, en lecture seule
    Audit {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Sortie JSON
        #[arg(long)]
        json: bool,
        /// Ne pas mesurer la taille de target/ (plus rapide sur un gros projet)
        #[arg(long)]
        no_target_size: bool,
    },
    /// Opérations sur le catalogue de recettes
    Catalog {
        /// Dossier racine du catalogue
        #[arg(long, env = "HOPLA_CATALOG", default_value = "catalog")]
        dir: PathBuf,
        #[command(subcommand)]
        cmd: CatalogCmd,
    },
}

#[derive(Subcommand)]
enum CatalogCmd {
    /// Valide toutes les recettes (schéma et règles métier)
    Validate,
    /// Écrit index.json, ou vérifie qu'il est à jour avec --check
    Index {
        #[arg(long)]
        check: bool,
    },
    /// Recherche des recettes ; sortie compacte
    Search {
        #[arg(default_value = "")]
        query: String,
        #[arg(long)]
        language: Option<String>,
        /// Inclure les recettes obsolètes ou rejetées
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Affiche une recette complète (JSON)
    Get { id: String },
    /// Liste les URL sources (pour la vérification des liens)
    Urls,
}

fn run() -> Result<ExitCode> {
    match Cli::parse().cmd {
        Cmd::Audit {
            path,
            json,
            no_target_size,
        } => {
            let report = audit::run(&path, !no_target_size)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                audit::print_text(&report);
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Catalog { dir, cmd } => {
            let recipes = dir.join("recipes");
            let (loaded, bad) = catalog::load(&recipes)?;
            match cmd {
                CatalogCmd::Validate => {
                    for (p, errs) in &bad {
                        for e in errs {
                            eprintln!("ERREUR {} : {e}", p.display());
                        }
                    }
                    println!(
                        "{} recette(s) valide(s), {} invalide(s)",
                        loaded.len(),
                        bad.len()
                    );
                    return Ok(if bad.is_empty() {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    });
                }
                _ if !bad.is_empty() => bail!(
                    "{} recette(s) invalide(s) : lancer `hopla catalog validate`",
                    bad.len()
                ),
                CatalogCmd::Index { check } => {
                    let json = catalog::index_json(&catalog::build_index(&loaded, &dir))?;
                    let index = dir.join("index.json");
                    if check {
                        if std::fs::read_to_string(&index).ok().as_deref() != Some(json.as_str()) {
                            bail!(
                                "{} n'est pas à jour : lancer `hopla catalog index`",
                                index.display()
                            );
                        }
                        println!("index à jour ({} recettes)", loaded.len());
                    } else {
                        std::fs::write(&index, json)?;
                        println!("{} écrit ({} recettes)", index.display(), loaded.len());
                    }
                }
                CatalogCmd::Search {
                    query,
                    language,
                    all,
                    json,
                } => {
                    let hits = catalog::search(&loaded, &query, language.as_deref(), all);
                    if json {
                        let v: Vec<_> = hits.iter().map(|(s, r)| serde_json::json!({"id": r.id, "title": r.title, "status": r.status, "confidence": r.confidence, "score": s})).collect();
                        println!("{}", serde_json::to_string_pretty(&v)?);
                    } else if hits.is_empty() {
                        println!("aucune recette");
                    } else {
                        for (_, r) in hits {
                            println!(
                                "{:<32} {:<9} {:<6} {}",
                                r.id,
                                format!("{:?}", r.status).to_lowercase(),
                                format!("{:?}", r.confidence).to_lowercase(),
                                r.title
                            );
                        }
                    }
                }
                CatalogCmd::Get { id } => println!(
                    "{}",
                    serde_json::to_string_pretty(catalog::get(&loaded, &id)?)?
                ),
                CatalogCmd::Urls => {
                    let mut urls: Vec<&str> = loaded
                        .iter()
                        .flat_map(|l| l.recipe.source_urls.iter().map(String::as_str))
                        .collect();
                    urls.sort_unstable();
                    urls.dedup();
                    for u in urls {
                        println!("{u}");
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("erreur : {e:#}");
            ExitCode::FAILURE
        }
    }
}
