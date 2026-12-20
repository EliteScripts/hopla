//! GitHub Actions workflow edits (HCS-024): insert one pinned `uses:` step, line-based, so every
//! other byte of the file is kept. No YAML re-serialization.

/// Directory a workflow op targets (the `file` value of such an op).
pub const WORKFLOWS: &str = ".github/workflows";

const TOOLCHAIN: [&str; 3] = [
    "dtolnay/rust-toolchain",
    "actions-rust-lang/setup-rust-toolchain",
    "rustup",
];

/// The step runs the `cargo` command (a word, not part of another name).
fn runs_cargo(t: &str) -> bool {
    t.split(|c: char| c.is_whitespace() || ";&|()'\"".contains(c))
        .any(|w| w == "cargo")
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

/// Line content without its ending.
fn body(l: &str) -> &str {
    l.trim_end_matches(['\n', '\r'])
}

fn blank_or_comment(l: &str) -> bool {
    let t = l.trim();
    t.is_empty() || t.starts_with('#')
}

/// `run: |`, `- >-`, `key: |2 # note`: a block scalar header.
fn block_scalar_header(l: &str) -> bool {
    let t = body(l).trim();
    let t = t.split(" #").next().unwrap_or(t).trim_end();
    let Some(tok) = t.rsplit(' ').next() else {
        return false;
    };
    let mut c = tok.chars();
    matches!(c.next(), Some('|' | '>'))
        && c.all(|x| x == '-' || x == '+' || x.is_ascii_digit())
        && (t.contains(": ") || t.starts_with("- "))
}

/// true for lines inside a block scalar (script text, never YAML structure).
fn scalar_mask(lines: &[&str]) -> Vec<bool> {
    let mut mask = vec![false; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        if block_scalar_header(lines[i]) {
            let parent = indent(body(lines[i]));
            let mut j = i + 1;
            while j < lines.len()
                && (body(lines[j]).trim().is_empty() || indent(body(lines[j])) > parent)
            {
                mask[j] = true;
                j += 1;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    mask
}

/// A `steps:` list: dash column and the line range of each step.
struct Steps {
    dash: usize,
    steps: Vec<(usize, usize)>, // [start, end) line indexes
}

fn steps_blocks(lines: &[&str], scalar: &[bool]) -> Vec<Steps> {
    let structural = |j: usize| !scalar[j] && !blank_or_comment(lines[j]);
    let mut out = Vec::new();
    for i in 0..lines.len() {
        let key = body(lines[i]).trim();
        if scalar[i] || !(key == "steps:" || key.starts_with("steps: #")) {
            continue;
        }
        let key_indent = indent(lines[i]);
        let Some(first) = (i + 1..lines.len()).find(|&j| structural(j)) else {
            continue;
        };
        let dash = indent(lines[first]);
        if dash < key_indent || !body(lines[first]).trim_start().starts_with("- ") {
            continue; // flow style, `-` alone, or empty list: never edited (HCS-024)
        }
        let mut steps: Vec<(usize, usize)> = Vec::new();
        let mut j = first;
        while j < lines.len() {
            if structural(j) {
                let d = indent(lines[j]);
                let item = body(lines[j]).trim_start().starts_with("- ");
                if d < dash || (d == dash && !item) {
                    break;
                }
                if d == dash {
                    if let Some(last) = steps.last_mut() {
                        last.1 = j;
                    }
                    steps.push((j, lines.len()));
                }
            }
            j += 1;
        }
        if let Some(last) = steps.last_mut() {
            last.1 = j;
        }
        out.push(Steps { dash, steps });
    }
    out
}

fn action_name(uses: &str) -> &str {
    uses.split('@').next().unwrap_or(uses)
}

/// The step's own `uses:` value refers to `action` (not a mention in a script or a comment).
fn uses_action(lines: &[&str], scalar: &[bool], (a, b): (usize, usize), action: &str) -> bool {
    (a..b).filter(|&k| !scalar[k]).any(|k| {
        let t = body(lines[k]).trim_start();
        let t = t.strip_prefix("- ").unwrap_or(t).trim_start();
        t.strip_prefix("uses:").is_some_and(|v| {
            let v = v
                .split(" #")
                .next()
                .unwrap_or(v)
                .trim()
                .trim_matches(['"', '\'']);
            v == action || v.starts_with(&format!("{action}@"))
        })
    })
}

/// Where the step goes in one `steps:` list, or `None` if this list is not eligible:
/// it must run cargo, lack the action, and have a checkout step. The step goes after the later of
/// the last checkout and the last toolchain step (rust-cache keys on the installed rustc).
fn insertion_line(lines: &[&str], scalar: &[bool], s: &Steps, action: &str) -> Option<usize> {
    let text = |&(a, b): &(usize, usize)| lines[a..b].concat();
    let all: Vec<String> = s.steps.iter().map(text).collect();
    if s.steps
        .iter()
        .any(|&r| uses_action(lines, scalar, r, action))
        || !all.iter().any(|t| runs_cargo(t))
    {
        return None;
    }
    let checkout = s
        .steps
        .iter()
        .rposition(|&r| uses_action(lines, scalar, r, "actions/checkout"))?;
    let toolchain = s.steps.iter().zip(&all).rposition(|(&r, t)| {
        TOOLCHAIN[..2]
            .iter()
            .any(|k| uses_action(lines, scalar, r, k))
            || t.contains(TOOLCHAIN[2])
    });
    let anchor = toolchain.map_or(checkout, |tc| tc.max(checkout));
    let (start, end) = s.steps[anchor];
    // After the anchor's last content line, before trailing blanks/comments.
    Some(
        (start..end).rev().find(|&k| {
            scalar[k] && !body(lines[k]).trim().is_empty() || !blank_or_comment(lines[k])
        })? + 1,
    )
}

fn plan(name: &str, text: &str, uses: &str) -> Vec<(usize, usize)> {
    if crate::audit::is_release_workflow(name, text) {
        return Vec::new();
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let scalar = scalar_mask(&lines);
    let mut at: Vec<(usize, usize)> = steps_blocks(&lines, &scalar)
        .iter()
        .filter_map(|s| insertion_line(&lines, &scalar, s, action_name(uses)).map(|l| (l, s.dash)))
        .collect();
    at.sort();
    at
}

/// True if a workflow could receive the step (HCS-024 detect).
pub fn missing(name: &str, text: &str, uses: &str) -> bool {
    !plan(name, text, uses).is_empty()
}

/// Insert `- uses: <uses> # <comment>` in every eligible `steps:` list. `None` if nothing changes.
/// Every original byte is kept, line endings included.
pub fn insert(name: &str, text: &str, uses: &str, comment: Option<&str>) -> Option<String> {
    let at = plan(name, text, uses);
    if at.is_empty() {
        return None;
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let step = match comment {
        Some(c) => format!("- uses: {uses} # {c}"),
        None => format!("- uses: {uses}"),
    };
    let mut out = String::with_capacity(text.len() + at.len() * 80);
    let mut next = at.iter().peekable();
    for i in 0..=lines.len() {
        while let Some(&&(line, dash)) = next.peek() {
            if line != i {
                break;
            }
            // The line before ends the anchor step: reuse its ending, add one if the file had none.
            let prev = lines[i - 1];
            let nl = if prev.ends_with("\r\n") { "\r\n" } else { "\n" };
            if !prev.ends_with('\n') {
                out.push_str(nl);
            }
            out.push_str(&" ".repeat(dash));
            out.push_str(&step);
            if prev.ends_with('\n') {
                out.push_str(nl);
            }
            next.next();
        }
        if let Some(l) = lines.get(i) {
            out.push_str(l);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const RC: &str = "Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0";

    const CI: &str = "name: ci
on: [push, pull_request]
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      # toolchain first
      - run: |
          rustup toolchain install stable
          rustup default stable

      - run: cargo test --locked
  lint:
    runs-on: ubuntu-latest
    steps:
    - uses: actions/checkout@v4
    - run: cargo clippy
  docs:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: npm test
";

    #[test]
    fn inserts_after_toolchain_in_each_cargo_job_only() {
        let out = insert("ci.yml", CI, RC, Some("v2.9.3")).unwrap();
        let want = CI
            .replace(
                "          rustup default stable\n",
                &format!("          rustup default stable\n      - uses: {RC} # v2.9.3\n"),
            )
            .replace(
                "    - uses: actions/checkout@v4\n    - run: cargo clippy",
                &format!("    - uses: actions/checkout@v4\n    - uses: {RC} # v2.9.3\n    - run: cargo clippy"),
            );
        assert_eq!(out, want);
        assert!(missing("ci.yml", CI, RC));
        assert!(!missing("ci.yml", &out, RC), "apply must clear detect");
        assert_eq!(
            insert("ci.yml", &out, RC, Some("v2.9.3")),
            None,
            "idempotent"
        );
    }

    #[test]
    fn release_workflows_and_unanchored_lists_are_untouched() {
        let rel = "name: release\non:\n  push:\n    tags: ['v*']\njobs:\n  b:\n    steps:\n      - uses: actions/checkout@v4\n      - run: cargo build --release\n";
        assert!(!missing("release.yml", rel, RC));
        assert_eq!(insert("release.yml", rel, RC, None), None);
        let no_checkout = "on: push\njobs:\n  a:\n    steps:\n      - run: cargo test\n";
        assert!(!missing("ci.yml", no_checkout, RC));
    }

    #[test]
    fn scripts_and_mentions_are_not_structure() {
        // A `steps:` list inside a block scalar is script text; a mention in `run` is not `uses:`.
        let src = "on: push\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@v4\n      - run: |\n          steps:\n            - uses: actions/checkout@v4\n            - run: cargo test\n          echo Swatinem/rust-cache\n      - run: cargo test\n";
        let out = insert("ci.yml", src, RC, None).unwrap();
        assert_eq!(out.matches(RC).count(), 1);
        assert!(out.contains(&format!(
            "      - uses: actions/checkout@v4\n      - uses: {RC}\n      - run: |"
        )));
    }

    #[test]
    fn mixed_line_endings_are_kept_byte_for_byte() {
        let src = "on: push\r\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@v4\r\n      - run: cargo test\n\n\n";
        let out = insert("ci.yml", src, RC, None).unwrap();
        assert_eq!(out.replacen(&format!("      - uses: {RC}\r\n"), "", 1), src);
    }

    #[test]
    fn keeps_crlf_and_missing_final_newline() {
        let src = "on: push\r\njobs:\r\n  a:\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - run: cargo test";
        let out = insert("ci.yml", src, RC, None).unwrap();
        assert_eq!(
            out,
            format!(
                "on: push\r\njobs:\r\n  a:\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - uses: {RC}\r\n      - run: cargo test"
            )
        );
    }
}
