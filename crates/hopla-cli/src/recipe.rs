//! Modèle d'une recette du catalogue et règles de validation.
//! Le schéma JSON (schemas/recipe.schema.json) documente le même format ;
//! un test vérifie que les deux restent alignés.

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Économies de compilation (caches, linkers, pipelines).
    Compilation,
    /// Économies de développement (scripts, diagnostics, docs).
    Development,
    /// Économies IA (contexte, appels évités).
    Ai,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Proposed,
    Testing,
    Verified,
    Deprecated,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricKind {
    Measured,
    Estimated,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Lecture seule ou sans effet durable.
    Safe,
    /// Modifie une configuration du projet (réversible).
    ModifiesConfig,
    /// Supprime des données ou modifie le système : validation humaine obligatoire.
    Destructive,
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
pub struct Metric {
    pub kind: MetricKind,
    pub value: Option<f64>,
    pub unit: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub name: String,
    pub version: String,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeCommand {
    pub description: String,
    pub run: String,
    pub risk: Risk,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub os: String,
    pub cpu: String,
    pub rustc: String,
    pub cargo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Benchmark {
    pub scenario: Scenario,
    pub project: String,
    pub runs: u32,
    pub median_seconds: f64,
    pub peak_rss_mb: Option<f64>,
    pub target_size_mb: Option<f64>,
    pub environment: Environment,
    pub date: String,
    pub raw_results: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub schema_version: u32,
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: Category,
    pub tags: Vec<String>,
    pub language: String,
    pub compiler: String,
    pub compiler_version: String,
    pub operating_system: Vec<String>,
    pub build_system: String,
    pub dependencies: Vec<Dependency>,
    pub problem: String,
    pub diagnosis: String,
    pub solution: String,
    pub implementation_steps: Vec<String>,
    pub commands: Vec<RecipeCommand>,
    pub rollback_instructions: Vec<String>,
    pub validation_tests: Vec<String>,
    pub benchmark_before: Vec<Benchmark>,
    pub benchmark_after: Vec<Benchmark>,
    pub time_saved: Metric,
    pub cpu_saved: Metric,
    pub storage_saved: Metric,
    pub estimated_ai_tokens_saved: Metric,
    pub confidence: Confidence,
    pub source_urls: Vec<String>,
    pub license: String,
    pub author: String,
    pub creation_date: String,
    pub verification_date: Option<String>,
    pub last_update: String,
    pub reuse_count: u64,
    pub status: Status,
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn is_kebab(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn check_metric(name: &str, m: &Metric, errors: &mut Vec<String>) {
    match m.kind {
        MetricKind::Unknown => {
            if m.value.is_some() {
                errors.push(format!("{name} : kind=unknown interdit une valeur"));
            }
        }
        MetricKind::Measured | MetricKind::Estimated => {
            if m.value.is_none() || m.unit.as_deref().unwrap_or("").is_empty() {
                errors.push(format!("{name} : kind={:?} exige value et unit", m.kind));
            }
            if m.kind == MetricKind::Estimated && m.note.as_deref().unwrap_or("").is_empty() {
                errors.push(format!(
                    "{name} : une estimation doit expliquer sa méthode dans note"
                ));
            }
        }
    }
}

impl Recipe {
    /// Règles métier que le schéma JSON ne peut pas exprimer simplement.
    /// `file_stem` : nom du fichier sans extension, qui doit égaler l'id.
    pub fn validate(&self, file_stem: &str) -> Vec<String> {
        let mut e = Vec::new();
        if self.schema_version != SCHEMA_VERSION {
            e.push(format!(
                "schema_version {} non supportée (attendu {SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if !is_kebab(&self.id) {
            e.push(format!("id « {} » doit être en kebab-case", self.id));
        }
        if self.id != file_stem {
            e.push(format!(
                "id « {} » différent du nom de fichier « {file_stem} »",
                self.id
            ));
        }
        for (name, val) in [
            ("title", &self.title),
            ("problem", &self.problem),
            ("solution", &self.solution),
            ("license", &self.license),
            ("author", &self.author),
        ] {
            if val.trim().is_empty() {
                e.push(format!("{name} vide"));
            }
        }
        if self.source_urls.is_empty() {
            e.push("source_urls vide : toute recette doit citer sa source".into());
        }
        for u in &self.source_urls {
            if !u.starts_with("https://") {
                e.push(format!("source non https : {u}"));
            }
        }
        if self.rollback_instructions.is_empty() {
            e.push("rollback_instructions vide".into());
        }
        for (name, d) in [
            ("creation_date", Some(&self.creation_date)),
            ("last_update", Some(&self.last_update)),
            ("verification_date", self.verification_date.as_ref()),
        ] {
            if let Some(d) = d {
                if !is_date(d) {
                    e.push(format!("{name} « {d} » n'est pas au format AAAA-MM-JJ"));
                }
            }
        }
        for b in self.benchmark_before.iter().chain(&self.benchmark_after) {
            if !is_date(&b.date) {
                e.push(format!("benchmark : date « {} » invalide", b.date));
            }
        }

        let metrics = [
            ("time_saved", &self.time_saved),
            ("cpu_saved", &self.cpu_saved),
            ("storage_saved", &self.storage_saved),
            ("estimated_ai_tokens_saved", &self.estimated_ai_tokens_saved),
        ];
        for (name, m) in metrics {
            check_metric(name, m, &mut e);
        }
        // Une économie « mesurée » doit être adossée à des benchmarks réels.
        let any_measured = metrics.iter().any(|(_, m)| m.kind == MetricKind::Measured);
        if any_measured && (self.benchmark_before.is_empty() || self.benchmark_after.is_empty()) {
            e.push("économie kind=measured sans benchmark_before et benchmark_after".into());
        }

        if self.status == Status::Verified {
            if self.verification_date.is_none() {
                e.push("status=verified exige verification_date".into());
            }
            if self.validation_tests.is_empty() {
                e.push("status=verified exige validation_tests".into());
            }
            if self.benchmark_before.is_empty() || self.benchmark_after.is_empty() {
                e.push("status=verified exige des benchmarks avant/après".into());
            }
            for b in self.benchmark_before.iter().chain(&self.benchmark_after) {
                // Traçabilité : un chiffre publié doit pointer vers ses mesures brutes.
                if b.raw_results.as_deref().unwrap_or("").is_empty() {
                    e.push(format!(
                        "benchmark {:?} : raw_results obligatoire pour status=verified",
                        b.scenario
                    ));
                }
                if b.runs < 3 {
                    e.push(format!(
                        "benchmark {:?} : {} exécution(s), minimum 3 pour une médiane",
                        b.scenario, b.runs
                    ));
                }
            }
            // Avant/après : même scénario, même projet, même environnement.
            for a in &self.benchmark_after {
                let matched = self.benchmark_before.iter().any(|b| {
                    b.scenario == a.scenario
                        && b.project == a.project
                        && b.environment == a.environment
                });
                if !matched {
                    e.push(format!("benchmark_after {:?} sans benchmark_before comparable (même projet et environnement)", a.scenario));
                }
            }
        }
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_et_ids() {
        assert!(is_date("2026-12-19"));
        assert!(!is_date("2026-1-19"));
        assert!(is_kebab("rust-sccache-local"));
        assert!(!is_kebab("Rust_sccache"));
        assert!(!is_kebab("a--b"));
    }

    #[test]
    fn metrique_inconnue_sans_valeur() {
        let mut e = Vec::new();
        check_metric(
            "t",
            &Metric {
                kind: MetricKind::Unknown,
                value: Some(1.0),
                unit: None,
                note: None,
            },
            &mut e,
        );
        assert_eq!(e.len(), 1);
        e.clear();
        check_metric(
            "t",
            &Metric {
                kind: MetricKind::Estimated,
                value: Some(1.0),
                unit: Some("s".into()),
                note: None,
            },
            &mut e,
        );
        assert_eq!(e.len(), 1, "une estimation sans méthode doit être refusée");
    }

    const SCHEMA: &str = include_str!("../../../schemas/recipe.schema.json");
    const SAMPLE: &str = include_str!("../../../catalog/recipes/rust-sccache-local.json");

    fn keys(v: &serde_json::Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    }

    /// Le schéma JSON et la struct Rust doivent décrire exactement les mêmes champs.
    #[test]
    fn schema_aligne_sur_struct() {
        let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
        let recipe: Recipe = serde_json::from_str(SAMPLE).unwrap();
        let ser = serde_json::to_value(&recipe).unwrap();
        assert_eq!(keys(&ser), keys(&schema["properties"]));
        let mut req: Vec<String> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        req.sort();
        assert_eq!(keys(&ser), req);
        let m = serde_json::to_value(&recipe.time_saved).unwrap();
        assert_eq!(keys(&m), keys(&schema["$defs"]["metric"]["properties"]));
    }

    #[test]
    fn verified_sans_preuve_refuse() {
        let mut r: Recipe = serde_json::from_str(SAMPLE).unwrap();
        assert!(r.validate("rust-sccache-local").is_empty());
        r.status = Status::Verified;
        r.time_saved = Metric {
            kind: MetricKind::Measured,
            value: Some(12.0),
            unit: Some("s".into()),
            note: None,
        };
        let e = r.validate("rust-sccache-local");
        assert!(e.iter().any(|m| m.contains("verification_date")), "{e:?}");
        assert!(
            e.iter().any(|m| m.contains("benchmarks avant/après")),
            "{e:?}"
        );
        assert!(
            e.iter().any(|m| m.contains("kind=measured sans benchmark")),
            "{e:?}"
        );
        assert!(!r.validate("autre-nom").is_empty());
        // Benchmark complet mais sans mesures brutes : refusé.
        let env = Environment {
            os: "l".into(),
            cpu: "c".into(),
            rustc: "r".into(),
            cargo: "g".into(),
        };
        let b = Benchmark {
            scenario: Scenario::Cold,
            project: "p".into(),
            runs: 5,
            median_seconds: 1.0,
            peak_rss_mb: None,
            target_size_mb: None,
            environment: env,
            date: "2026-12-19".into(),
            raw_results: None,
        };
        r.benchmark_before = vec![b.clone()];
        r.benchmark_after = vec![b];
        r.verification_date = Some("2026-12-19".into());
        let e = r.validate("rust-sccache-local");
        assert!(
            e.iter().any(|m| m.contains("raw_results obligatoire")),
            "{e:?}"
        );
    }
}
