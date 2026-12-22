//! HCS-053: an appeal sets aside a `block` from a model reviewer when every finding is refuted by a
//! checked fact: a quote on a live official page, or in the text of an HCS rule of SPEC.md.

use crate::check::quote_found;
use crate::evidence::{AppealCheck, AppealEvidence, today};
use crate::recipe::url_allowed;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appeal {
    /// sha256 of the review file it answers: a new review is a new appeal.
    pub review_sha256: String,
    pub refute: Vec<Refute>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refute {
    /// 1-based index into the review's `findings`.
    pub finding: usize,
    pub quote: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub spec: Option<String>,
}

impl Refute {
    pub fn source(&self) -> String {
        self.url
            .clone()
            .or_else(|| self.spec.clone())
            .unwrap_or_default()
    }
}

fn is_rule_id(s: &str) -> bool {
    s.len() == 7 && s.starts_with("HCS-") && s[4..].bytes().all(|b| b.is_ascii_digit())
}

/// Static errors of an appeal against the review it answers (`findings` = number of findings).
pub fn validate(a: &Appeal, findings: usize, official: &[String]) -> Vec<String> {
    let mut e = Vec::new();
    if a.refute.is_empty() {
        e.push("no `refute` entry".into());
    }
    for (i, r) in a.refute.iter().enumerate() {
        let at = format!("refute {}", i + 1);
        if r.finding == 0 || r.finding > findings {
            e.push(format!("{at}: finding {} out of 1..={findings}", r.finding));
        }
        let n = r.quote.chars().count();
        if n == 0 || n > 200 {
            e.push(format!("{at}: quote must be 1-200 chars (HCS-011)"));
        }
        match (&r.url, &r.spec) {
            (Some(u), None) if u.starts_with("https://") && url_allowed(u, official) => {}
            (Some(u), None) => e.push(format!("{at}: not an allowed official source: {u}")),
            (None, Some(s)) if is_rule_id(s) => {}
            (None, Some(s)) => e.push(format!("{at}: `spec` must be a rule id like HCS-020: {s}")),
            _ => e.push(format!("{at}: exactly one of `url` or `spec`")),
        }
    }
    e
}

/// Findings no `refute` entry answers: while one is left, the block holds.
pub fn unrefuted(a: &Appeal, findings: usize) -> Vec<usize> {
    (1..=findings)
        .filter(|f| !a.refute.iter().any(|r| r.finding == *f))
        .collect()
}

/// The text of one rule in SPEC.md: its `- **HCS-xxx**` line and the indented lines under it.
pub fn rule_text(spec: &str, id: &str) -> Option<String> {
    let head = format!("- **{id}**");
    let mut lines = spec.lines().skip_while(|l| !l.starts_with(&head));
    let first = lines.next()?;
    let rest = lines.take_while(|l| l.starts_with(char::is_whitespace) && !l.trim().is_empty());
    Some(
        std::iter::once(first)
            .chain(rest)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// Markdown emphasis and code marks are layout, not words.
fn plain(s: &str) -> String {
    s.replace(['`', '*'], "")
}

pub fn check(
    a: &Appeal,
    recipe_sha: &str,
    spec: Option<&str>,
    fetch: &mut dyn FnMut(&str) -> Result<String, String>,
    cache: &mut BTreeMap<String, Result<String, String>>,
) -> AppealEvidence {
    let results = a
        .refute
        .iter()
        .map(|r| {
            let found = match (&r.url, &r.spec) {
                (Some(u), None) => cache
                    .entry(u.clone())
                    .or_insert_with(|| fetch(u))
                    .as_ref()
                    .is_ok_and(|p| quote_found(p, &r.quote)),
                (None, Some(id)) => spec
                    .and_then(|s| rule_text(s, id))
                    .is_some_and(|t| quote_found(&plain(&t), &plain(&r.quote))),
                _ => false,
            };
            AppealCheck {
                finding: r.finding,
                source: r.source(),
                found,
            }
        })
        .collect();
    AppealEvidence {
        recipe_sha256: recipe_sha.into(),
        review_sha256: a.review_sha256.clone(),
        checked: today(),
        results,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "\
- **HCS-003** Free text is limited to `title` (1–72 chars). A recipe MUST NOT contain prose.
- **HCS-020** `detect` is a list:
  - or `cargo_unset = \"<key>\"`: no `CARGO_*` variable and no `RUSTC_WRAPPER` sets it;
  - or `exists_any = [...]`.
- **HCS-021** `apply` MUST be declarative.
";

    fn appeal(refute: Vec<Refute>) -> Appeal {
        Appeal {
            review_sha256: "r".into(),
            refute,
        }
    }

    fn spec(finding: usize, id: &str, quote: &str) -> Refute {
        Refute {
            finding,
            quote: quote.into(),
            url: None,
            spec: Some(id.into()),
        }
    }

    #[test]
    fn a_spec_quote_is_matched_in_its_own_rule_only_hcs053() {
        let t = rule_text(SPEC, "HCS-020").unwrap();
        assert!(t.contains("exists_any") && !t.contains("declarative"));
        let mut no_net = |_: &str| -> Result<String, String> { panic!("no fetch for spec") };
        let a = appeal(vec![
            spec(
                1,
                "HCS-020",
                "no CARGO_* variable and no RUSTC_WRAPPER sets it",
            ),
            spec(2, "HCS-021", "no RUSTC_WRAPPER sets it"),
            spec(3, "HCS-099", "anything"),
        ]);
        let ev = check(&a, "s", Some(SPEC), &mut no_net, &mut BTreeMap::new());
        let found: Vec<bool> = ev.results.iter().map(|r| r.found).collect();
        assert_eq!(found, [true, false, false]);
    }

    #[test]
    fn a_url_quote_is_checked_on_the_fetched_page_once_hcs053() {
        let mut calls = 0;
        let mut fetch = |_: &str| -> Result<String, String> {
            calls += 1;
            Ok("<p>One of these container engines is <b>required</b>.</p>".into())
        };
        let url = |f, q: &str| Refute {
            finding: f,
            quote: q.into(),
            url: Some("https://github.com/cross-rs/cross".into()),
            spec: None,
        };
        let a = appeal(vec![
            url(1, "container engines is required"),
            url(2, "not there"),
        ]);
        let ev = check(&a, "s", None, &mut fetch, &mut BTreeMap::new());
        assert_eq!(calls, 1);
        assert!(ev.results[0].found && !ev.results[1].found);
    }

    #[test]
    fn every_finding_needs_a_refutation_from_an_allowed_source_hcs053() {
        let official = vec!["https://github.com/mozilla/sccache".to_string()];
        let mut a = appeal(vec![spec(1, "HCS-003", "A recipe MUST NOT contain prose")]);
        assert_eq!(validate(&a, 1, &official), Vec::<String>::new());
        assert_eq!(validate(&a, 2, &official), Vec::<String>::new());
        assert_eq!(unrefuted(&a, 2), [2]);
        assert!(validate(&a, 0, &official)[0].contains("out of"));
        a.refute.push(Refute {
            finding: 2,
            quote: "x".into(),
            url: Some("https://example.com/".into()),
            spec: None,
        });
        assert!(validate(&a, 2, &official)[0].contains("not an allowed official source"));
        a.refute[1].url = None;
        a.refute[1].spec = Some("rule 3".into());
        assert!(validate(&a, 2, &official)[0].contains("rule id"));
    }
}
