//! Audit local et en lecture seule d'un projet Cargo.
//! Aucun fichier n'est modifié, aucune donnée ne quitte la machine.
//! Seuls les fichiers de configuration de build sont lus : Cargo.toml,
//! .cargo/config(.toml), Dockerfile*, .github/workflows/*.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Suggestion,
    Warning,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub id: &'static str,
    pub severity: Severity,
    pub title: String,
    pub evidence: String,
    /// Recette du catalogue (ou du backlog) à consulter.
    pub recipe: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub project: String,
    pub rustc: Option<String>,
    pub workspace_members: usize,
    /// Mesure réelle (octets), pas une estimation.
    pub target_size_bytes: Option<u64>,
    pub findings: Vec<Finding>,
}

fn read_toml(path: &Path) -> Option<toml::Value> {
    fs::read_to_string(path)
        .ok()?
        .parse::<toml::Table>()
        .ok()
        .map(toml::Value::Table)
}

fn get<'a>(v: &'a toml::Value, keys: &[&str]) -> Option<&'a toml::Value> {
    keys.iter().try_fold(v, |acc, k| acc.get(k))
}

/// Configs Cargo par ordre de priorité : dossier du projet puis ses parents,
/// puis $CARGO_HOME/config.toml. Chaque entrée garde le dossier qui contient
/// `.cargo/`, base des chemins relatifs.
fn cargo_configs(root: &Path) -> Vec<(PathBuf, toml::Value)> {
    let mut out = Vec::new();
    let read = |dir: &Path| {
        ["config.toml", "config"]
            .iter()
            .map(|n| dir.join(n))
            .find(|p| p.is_file())
            .and_then(|p| read_toml(&p))
    };
    for dir in root.ancestors() {
        if let Some(v) = read(&dir.join(".cargo")) {
            out.push((dir.to_path_buf(), v));
        }
    }
    let home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")));
    if let Some(h) = home {
        // Évite de lire deux fois ~/.cargo si le projet est sous $HOME.
        if !out.iter().any(|(d, _)| d.join(".cargo") == h) {
            if let Some(v) = read(&h) {
                out.push((h.parent().map(Path::to_path_buf).unwrap_or_default(), v));
            }
        }
    }
    out
}

fn cfg_get<'a>(
    cfgs: &'a [(PathBuf, toml::Value)],
    keys: &[&str],
) -> Option<(&'a Path, &'a toml::Value)> {
    cfgs.iter()
        .find_map(|(d, v)| get(v, keys).map(|x| (d.as_path(), x)))
}

fn in_path(bin: &str) -> bool {
    env::var_os("PATH").is_some_and(|p| env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

/// Taille d'un répertoire sans suivre les liens symboliques.
fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(|e| e.ok())
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

fn files_matching(dir: &Path, pred: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(&pred))
        .collect();
    v.sort();
    v
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

fn human(bytes: u64) -> String {
    const U: [&str; 4] = ["o", "Kio", "Mio", "Gio"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", U[i])
}

/// Heuristique textuelle volontairement prudente : en cas de doute, c'est une release.
fn is_release_workflow(name: &str, txt: &str) -> bool {
    let lname = name.to_lowercase();
    if lname.contains("release") || lname.contains("publish") || lname.contains("deploy") {
        return true;
    }
    // Section `on:` uniquement (jusqu'à la clé suivante de premier niveau).
    let on: String = txt
        .lines()
        .skip_while(|l| !l.starts_with("on:"))
        .take_while(|l| {
            l.starts_with("on:")
                || l.starts_with(' ')
                || l.starts_with('\t')
                || l.trim().is_empty()
                || l.trim_start().starts_with('#')
        })
        .collect::<Vec<_>>()
        .join("\n");
    let dev = ["pull_request", "branches", "schedule", "merge_group"]
        .iter()
        .any(|k| on.contains(k))
        || on.trim() == "on: push"
        || on.contains("on: [push");
    let rel = on.contains("tags") || on.contains("release") || on.contains("workflow_dispatch");
    rel && !dev
}

pub fn run(root: &Path, measure_target: bool) -> Result<Report> {
    let root = root
        .canonicalize()
        .with_context(|| format!("chemin introuvable : {}", root.display()))?;
    let manifest_path = root.join("Cargo.toml");
    if !manifest_path.is_file() {
        bail!(
            "pas de Cargo.toml dans {} : HOPLA V1 ne gère que les projets Cargo",
            root.display()
        );
    }
    let manifest = read_toml(&manifest_path).context("Cargo.toml illisible ou invalide")?;
    let cfgs = cargo_configs(&root);
    let mut f = Vec::new();

    // rustc lancé hors du projet : évite qu'un rust-toolchain.toml déclenche un téléchargement.
    let rustc = Command::new("rustc")
        .arg("-V")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());

    let members = get(&manifest, &["workspace", "members"])
        .and_then(|m| m.as_array())
        .map_or(0, |a| a.len());

    // Cargo.lock : reproductibilité des builds et efficacité des caches CI.
    let lock = root.join("Cargo.lock").is_file();
    if !lock {
        f.push(Finding { id: "cargo-lock-missing", severity: Severity::Warning, title: "Cargo.lock absent".into(), evidence: "aucun Cargo.lock à la racine : les clés de cache CI et les builds ne sont pas reproductibles".into(), recipe: None });
    }

    // sccache : variable d'environnement ou build.rustc-wrapper.
    let env_wrapper = env::var("RUSTC_WRAPPER").ok().filter(|s| !s.is_empty());
    let cfg_wrapper = cfg_get(&cfgs, &["build", "rustc-wrapper"])
        .and_then(|(_, v)| v.as_str())
        .map(String::from);
    match env_wrapper.or(cfg_wrapper) {
        None => f.push(Finding { id: "no-compiler-cache", severity: Severity::Suggestion, title: "Aucun cache de compilation (rustc-wrapper) configuré".into(), evidence: "ni RUSTC_WRAPPER ni build.rustc-wrapper dans les configs Cargo (projet, parents, $CARGO_HOME)".into(), recipe: Some("rust-sccache-local") }),
        Some(w) => {
            let bin = Path::new(&w).file_name().and_then(|n| n.to_str()).unwrap_or(&w).to_string();
            if !Path::new(&w).is_file() && !in_path(&bin) {
                f.push(Finding { id: "wrapper-missing", severity: Severity::Warning, title: format!("rustc-wrapper « {w} » introuvable"), evidence: "le wrapper configuré n'est ni un chemin existant ni dans le PATH : cargo échouera".into(), recipe: Some("rust-sccache-local") });
            } else {
                f.push(Finding { id: "compiler-cache", severity: Severity::Info, title: format!("Cache de compilation actif : {w}"), evidence: "rustc-wrapper configuré".into(), recipe: None });
            }
        }
    }

    // Profil dev : niveau d'infos de débogage.
    match get(&manifest, &["profile", "dev", "debug"]) {
        None => f.push(Finding {
            id: "dev-debuginfo-default",
            severity: Severity::Suggestion,
            title: "Profil dev avec infos de débogage complètes (défaut)".into(),
            evidence: "[profile.dev] debug non défini dans Cargo.toml".into(),
            recipe: Some("rust-dev-debuginfo-reduce"),
        }),
        Some(v) => f.push(Finding {
            id: "dev-debuginfo",
            severity: Severity::Info,
            title: format!("Profil dev : debug = {v}"),
            evidence: "réglé explicitement".into(),
            recipe: None,
        }),
    }

    // Linker : on rapporte la configuration, sans juger (dépend de la cible et de la version).
    let linker_cfg = {
        let rustflags = env::var("RUSTFLAGS")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| cfg_get(&cfgs, &["build", "rustflags"]).map(|(_, v)| v.to_string()))
            .unwrap_or_default();
        let target_linker = cfgs
            .iter()
            .filter_map(|(_, c)| get(c, &["target"]).and_then(|t| t.as_table()))
            .flat_map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.get("linker").map(|l| format!("{k}: {l}")))
            })
            .collect::<Vec<_>>()
            .join(", ");
        Some(format!("{rustflags} {target_linker}").trim().to_string())
    };
    f.push(Finding {
        id: "linker",
        severity: Severity::Info,
        title: "Configuration du linker".into(),
        evidence: match linker_cfg.filter(|s| !s.is_empty()) {
            Some(s) => s,
            None => "linker par défaut de la cible (aucune surcharge)".into(),
        },
        recipe: Some("rust-fast-linker"),
    });

    // Docker : cargo-chef ou montages de cache BuildKit.
    for df in files_matching(&root, |n| {
        n.starts_with("Dockerfile") || n.ends_with(".Dockerfile")
    }) {
        let txt = fs::read_to_string(&df).unwrap_or_default();
        if txt.contains("cargo build")
            && !txt.contains("cargo chef")
            && !txt.contains("--mount=type=cache")
        {
            f.push(Finding {
                id: "docker-no-dep-cache",
                severity: Severity::Suggestion,
                title: format!(
                    "{} recompile toutes les dépendances à chaque changement de code",
                    rel(&root, &df)
                ),
                evidence: "cargo build sans cargo-chef ni --mount=type=cache".into(),
                recipe: Some("rust-docker-cargo-chef"),
            });
        }
    }

    // GitHub Actions : cache et compilation incrémentale.
    let wf_dir = root.join(".github/workflows");
    for wf in files_matching(&wf_dir, |n| n.ends_with(".yml") || n.ends_with(".yaml")) {
        let txt = fs::read_to_string(&wf).unwrap_or_default();
        if !txt.contains("cargo ") {
            continue;
        }
        let name = rel(&root, &wf);
        // Workflow de release (tags, déclenchement manuel seul, nom explicite) : on n'y
        // conseille pas de cache, c'est un vecteur connu d'empoisonnement de cache.
        if is_release_workflow(&name, &txt) {
            f.push(Finding {
                id: "ci-release-no-cache-ok",
                severity: Severity::Info,
                title: format!("{name} : workflow de release, pas de cache conseillé"),
                evidence: "déclenché par tag, release ou manuellement : build propre préférable"
                    .into(),
                recipe: None,
            });
            continue;
        }
        let rust_cache = txt.contains("Swatinem/rust-cache");
        if !rust_cache && !txt.contains("actions/cache") && !txt.contains("sccache") {
            f.push(Finding {
                id: "ci-no-cache",
                severity: Severity::Suggestion,
                title: format!("{name} : aucun cache Cargo en CI"),
                evidence: "ni Swatinem/rust-cache, ni actions/cache, ni sccache".into(),
                recipe: Some("rust-ci-cache"),
            });
        }
        // rust-cache désactive déjà l'incrémental ; sinon on le signale.
        if !rust_cache && !txt.contains("CARGO_INCREMENTAL") {
            f.push(Finding {
                id: "ci-incremental",
                severity: Severity::Info,
                title: format!("{name} : compilation incrémentale non désactivée en CI"),
                evidence: "CARGO_INCREMENTAL absent".into(),
                recipe: Some("rust-ci-incremental-off"),
            });
        }
        if txt.contains("cargo test") && !txt.contains("nextest") {
            f.push(Finding {
                id: "ci-tests-runner",
                severity: Severity::Info,
                title: format!("{name} : tests via cargo test"),
                evidence: "cargo-nextest non utilisé ; gain à mesurer sur le projet".into(),
                recipe: Some("rust-nextest"),
            });
        }
    }

    // target/ : mesure réelle de l'espace occupé.
    // Priorité Cargo : CARGO_TARGET_DIR, puis build.target-dir (relatif au dossier parent de .cargo/).
    let (target, shared) = match env::var_os("CARGO_TARGET_DIR").filter(|s| !s.is_empty()) {
        Some(t) => (root.join(t), true),
        None => match cfg_get(&cfgs, &["build", "target-dir"])
            .and_then(|(d, v)| v.as_str().map(|s| d.join(s)))
        {
            Some(t) => {
                let shared = !t.starts_with(&root);
                (t, shared)
            }
            None => (root.join("target"), false),
        },
    };
    let target_size_bytes = (measure_target && target.is_dir()).then(|| dir_size(&target));
    if let Some(sz) = target_size_bytes {
        let sev = if sz > 10 * 1024 * 1024 * 1024 {
            Severity::Suggestion
        } else {
            Severity::Info
        };
        let scope = if shared {
            " (target-dir partagé : taille de tous les projets qui l'utilisent)"
        } else {
            ""
        };
        f.push(Finding {
            id: "target-size",
            severity: sev,
            title: format!("{} occupe {}", target.display(), human(sz)),
            evidence: format!("{sz} octets mesurés{scope}"),
            recipe: Some("rust-target-cleanup"),
        });
    }

    Ok(Report {
        project: root.display().to_string(),
        rustc,
        workspace_members: members,
        target_size_bytes,
        findings: f,
    })
}

pub fn print_text(r: &Report) {
    println!("Projet  : {}", r.project);
    println!("rustc   : {}", r.rustc.as_deref().unwrap_or("introuvable"));
    if r.workspace_members > 0 {
        println!("Workspace : {} membres", r.workspace_members);
    }
    println!();
    for f in &r.findings {
        let tag = match f.severity {
            Severity::Info => "info",
            Severity::Suggestion => "SUGG",
            Severity::Warning => "WARN",
        };
        println!("[{tag}] {} — {}", f.title, f.evidence);
        if let Some(rc) = f.recipe {
            println!("       recette : {rc}");
        }
    }
}
