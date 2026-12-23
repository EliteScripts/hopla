//! GitHub Actions workflow edits, line-based so every other byte of the file is kept
//! (no YAML re-serialization): insert one pinned `uses:` step (HCS-024), or add one input under
//! an existing step's `with:` (HCS-025), or replace a `cargo install` step (HCS-033).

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

/// A `steps:` list: dash column, the line range of each step, and whether its job runs on a
/// runner the CI benches ran on (HCS-035).
struct Steps {
    dash: usize,
    steps: Vec<(usize, usize)>, // [start, end) line indexes
    ubuntu: bool,
}

/// HCS-035: `ubuntu-latest` or `ubuntu-<major>.<minor>`, quoted or not, alone on the `runs-on:`
/// line. A matrix expression, a list, a label set, `-arm` or self-hosted runners do not match.
fn ubuntu_runner(value: &str) -> bool {
    let v = value.split(" #").next().unwrap_or(value).trim();
    let v = v.trim_matches(['"', '\'']);
    v == "ubuntu-latest"
        || v.strip_prefix("ubuntu-").is_some_and(|x| {
            let p: Vec<&str> = x.split('.').collect();
            p.len() == 2
                && p.iter()
                    .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// HCS-035: the mapping holding the `steps:` key at line `i` (its job) has a `runs-on:` key
/// naming an Ubuntu runner.
fn job_on_ubuntu(lines: &[&str], scalar: &[bool], i: usize) -> bool {
    let k = indent(lines[i]);
    let key = |j: usize| !scalar[j] && !blank_or_comment(lines[j]);
    let up = (0..i)
        .rev()
        .filter(|&j| key(j))
        .take_while(|&j| indent(lines[j]) >= k);
    let down = (i + 1..lines.len())
        .filter(|&j| key(j))
        .take_while(|&j| indent(lines[j]) >= k);
    up.chain(down).filter(|&j| indent(lines[j]) == k).any(|j| {
        body(lines[j])
            .trim()
            .strip_prefix("runs-on:")
            .is_some_and(ubuntu_runner)
    })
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
        let ubuntu = job_on_ubuntu(lines, scalar, i);
        out.push(Steps {
            dash,
            steps,
            ubuntu,
        });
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
    after_content(lines, scalar, start, end)
}

fn plan(name: &str, text: &str, uses: &str) -> Vec<(usize, usize)> {
    if crate::audit::is_release_workflow(name, text) {
        return Vec::new();
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let scalar = scalar_mask(&lines);
    if privileged(&lines, &scalar) {
        return Vec::new();
    }
    let mut at: Vec<(usize, usize)> = steps_blocks(&lines, &scalar)
        .iter()
        .filter(|s| s.ubuntu) // HCS-035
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
    let step = match comment {
        Some(c) => format!("- uses: {uses} # {c}"),
        None => format!("- uses: {uses}"),
    };
    let at = plan(name, text, uses)
        .into_iter()
        .map(|(line, dash)| (line, vec![format!("{}{step}", " ".repeat(dash))]))
        .collect();
    splice(text, at)
}

/// Insert whole lines (given without ending) before line indexes, sorted. `None` if `at` is empty.
fn splice(text: &str, at: Vec<(usize, Vec<String>)>) -> Option<String> {
    if at.is_empty() {
        return None;
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len() + at.len() * 80);
    let mut next = at.iter().peekable();
    for i in 0..=lines.len() {
        while let Some((line, new)) = next.peek() {
            if *line != i {
                break;
            }
            // Reuse the ending of the line before (of the last ended line if it has none);
            // add one if the file had none.
            let prev = lines[i - 1];
            let ended = lines[..i].iter().rev().find(|l| l.ends_with('\n'));
            let nl = if ended.is_some_and(|l| l.ends_with("\r\n")) {
                "\r\n"
            } else {
                "\n"
            };
            for (n, l) in new.iter().enumerate() {
                if n > 0 || !prev.ends_with('\n') {
                    out.push_str(nl);
                }
                out.push_str(l);
            }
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

/// Last content line of `[a, b)` + 1 (before trailing blanks and comments).
fn after_content(lines: &[&str], scalar: &[bool], a: usize, b: usize) -> Option<usize> {
    (a..b)
        .rev()
        .find(|&k| scalar[k] && !body(lines[k]).trim().is_empty() || !blank_or_comment(lines[k]))
        .map(|k| k + 1)
}

/// HCS-025: where `key: value` goes in one step, as (line, lines to insert), or `None`.
/// The step must use `action`, follow a checkout step, and have no `with:` input named `key`,
/// `<key>-*` or `*-<key>` (an explicit choice, such as `cache: ''` or `package-manager-cache: false`,
/// is kept). A `with:` that is not a block mapping is never edited.
fn input_at(
    lines: &[&str],
    scalar: &[bool],
    s: &Steps,
    n: usize,
    (action, key, value): (&str, &str, &str),
) -> Option<(usize, Vec<String>)> {
    let (a, b) = s.steps[n];
    if !uses_action(lines, scalar, (a, b), action)
        || !s.steps[..n]
            .iter()
            .any(|&r| uses_action(lines, scalar, r, "actions/checkout"))
    {
        return None;
    }
    // Column of the step's keys: after `- ` and its padding.
    let first = body(lines[a]);
    let kc = s.dash + 1 + first[s.dash + 1..].len() - first[s.dash + 1..].trim_start().len();
    let key_text = |k: usize| -> Option<&str> {
        let l = body(lines[k]);
        (!scalar[k] && !blank_or_comment(lines[k]) && (k == a || indent(l) == kc))
            .then(|| l.get(kc..).unwrap_or(""))
    };
    let Some(w) = (a..b).find(|&k| key_text(k).is_some_and(|t| t.starts_with("with:"))) else {
        let at = after_content(lines, scalar, a, b)?;
        let pad = " ".repeat(kc);
        return Some((
            at,
            vec![format!("{pad}with:"), format!("{pad}  {key}: {value}")],
        ));
    };
    let rest = key_text(w)?["with:".len()..].trim();
    if !(rest.is_empty() || rest.starts_with('#')) {
        return None; // flow mapping or scalar: never edited
    }
    let end = (w + 1..b)
        .find(|&k| !scalar[k] && !blank_or_comment(lines[k]) && indent(lines[k]) <= kc)
        .unwrap_or(b);
    let children: Vec<usize> = (w + 1..end)
        .filter(|&k| !scalar[k] && !blank_or_comment(lines[k]))
        .collect();
    let ci = children.first().map_or(kc + 2, |&k| indent(lines[k]));
    let taken = children
        .iter()
        .filter(|&&k| indent(lines[k]) == ci)
        .any(|&k| {
            let t = body(lines[k]).trim_start();
            t.split_once(':').is_some_and(|(name, _)| {
                let name = name.trim().trim_matches(['"', '\'']);
                name == key
                    || name.starts_with(&format!("{key}-"))
                    || name.ends_with(&format!("-{key}"))
            })
        });
    if taken {
        return None;
    }
    let at = after_content(lines, scalar, w, end)?;
    Some((at, vec![format!("{}{key}: {value}", " ".repeat(ci))]))
}

/// Workflows that run on `pull_request_target` handle untrusted code with elevated rights:
/// a dependency cache there is a cache-poisoning path, so HCS-025 never edits them.
fn privileged(lines: &[&str], scalar: &[bool]) -> bool {
    lines.iter().zip(scalar).any(|(l, s)| {
        !s && body(l)
            .split(" #")
            .next()
            .unwrap_or("")
            .contains("pull_request_target")
    })
}

fn input_plan(name: &str, text: &str, input: (&str, &str, &str)) -> Vec<(usize, Vec<String>)> {
    if crate::audit::is_release_workflow(name, text) {
        return Vec::new();
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let scalar = scalar_mask(&lines);
    if privileged(&lines, &scalar) {
        return Vec::new();
    }
    let mut at: Vec<(usize, Vec<String>)> = steps_blocks(&lines, &scalar)
        .iter()
        .filter(|s| s.ubuntu) // HCS-035
        .flat_map(|s| {
            let (lines, scalar) = (&lines, &scalar);
            (0..s.steps.len()).filter_map(move |n| input_at(lines, scalar, s, n, input))
        })
        .collect();
    at.sort();
    at
}

/// True if a step of the workflow could receive the input (HCS-025 detect).
pub fn input_missing(name: &str, text: &str, action: &str, key: &str) -> bool {
    // The value does not change eligibility.
    !input_plan(name, text, (action, key, "x")).is_empty()
}

/// Add `key: value` under `with:` of every eligible step using `action`. `None` if nothing changes.
pub fn set_input(name: &str, text: &str, action: &str, key: &str, value: &str) -> Option<String> {
    splice(text, input_plan(name, text, (action, key, value)))
}

/// HCS-026: where `KEY: "value"` goes in the workflow-level `env:`, as (line, lines), or `None`.
/// The workflow must not be a release workflow, must run cargo in a `steps:` list, and must not
/// mention `KEY` anywhere (YAML key, script or expression: any existing setting is kept).
fn env_at(name: &str, text: &str, key: &str, value: &str) -> Option<(usize, Vec<String>)> {
    if crate::audit::is_release_workflow(name, text) {
        return None;
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let scalar = scalar_mask(&lines);
    let mentions = lines.iter().any(|l| {
        let t = body(l).trim_start();
        !t.starts_with('#')
            && t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .any(|w| w == key)
    });
    // Every list that runs cargo must check out the code: those are the lists a HCS-024 step
    // reaches, so a variable such as RUSTC_WRAPPER never lands in a job without its tool.
    let lists = steps_blocks(&lines, &scalar);
    let cargo: Vec<&Steps> = lists
        .iter()
        .filter(|s| {
            s.steps
                .iter()
                .any(|&(a, b)| runs_cargo(&lines[a..b].concat()))
        })
        .collect();
    let all_checkout = cargo.iter().all(|s| {
        s.steps
            .iter()
            .any(|&r| uses_action(&lines, &scalar, r, "actions/checkout"))
    });
    // HCS-035: the variable is workflow-level, so every job that runs cargo must be on Ubuntu.
    let all_ubuntu = cargo.iter().all(|s| s.ubuntu);
    if mentions || cargo.is_empty() || !all_checkout || !all_ubuntu || privileged(&lines, &scalar) {
        return None;
    }
    let top = |k: usize| {
        (!scalar[k] && indent(lines[k]) == 0 && !blank_or_comment(lines[k])).then(|| body(lines[k]))
    };
    let entry = format!("{key}: \"{value}\"");
    if let Some(e) = (0..lines.len()).find(|&k| top(k).is_some_and(|t| t.starts_with("env:"))) {
        let rest = body(lines[e])["env:".len()..].trim();
        if !(rest.is_empty() || rest.starts_with('#')) {
            return None; // flow mapping: never edited
        }
        let end = (e + 1..lines.len())
            .find(|&k| top(k).is_some())
            .unwrap_or(lines.len());
        let ci = (e + 1..end)
            .find(|&k| !scalar[k] && !blank_or_comment(lines[k]))
            .map_or(2, |k| indent(lines[k]));
        let at = after_content(&lines, &scalar, e, end)?;
        return Some((at, vec![format!("{}{entry}", " ".repeat(ci))]));
    }
    // No workflow-level env: create it right before `jobs:`.
    let jobs = (0..lines.len()).find(|&k| top(k).is_some_and(|t| t.starts_with("jobs:")))?;
    if jobs == 0 {
        return None;
    }
    Some((jobs, vec!["env:".to_string(), format!("  {entry}")]))
}

/// True if a `steps:` list of the workflow uses `action` (its own `uses:`, any version).
pub fn uses_anywhere(text: &str, action: &str) -> bool {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let scalar = scalar_mask(&lines);
    steps_blocks(&lines, &scalar).iter().any(|s| {
        s.steps
            .iter()
            .any(|&r| uses_action(&lines, &scalar, r, action))
    })
}

/// True if the workflow could receive the variable (HCS-026 detect).
pub fn env_missing(name: &str, text: &str, key: &str) -> bool {
    env_at(name, text, key, "x").is_some()
}

/// Add `KEY: "value"` to the workflow-level `env:`. `None` if nothing changes.
pub fn set_env(name: &str, text: &str, key: &str, value: &str) -> Option<String> {
    splice(text, env_at(name, text, key, value).into_iter().collect())
}

/// Keys a replaceable `cargo install` step may have: all of them are valid on a `uses:` step too.
const INSTALL_KEYS: [&str; 4] = ["name", "id", "if", "run"];

/// HCS-033: the tool of a `run:` value that is exactly `cargo install <tool>`, with `--locked`
/// before or after the tool, `<tool>` in `tools`. Any other form is `None`.
fn install_tool<'a>(value: &str, tools: &'a [String]) -> Option<&'a str> {
    let v = value.trim();
    let v = match v.chars().next() {
        Some(q @ ('"' | '\'')) if v.len() >= 2 && v.ends_with(q) => &v[1..v.len() - 1],
        _ => v,
    };
    let w: Vec<&str> = v.split_whitespace().collect();
    let tool = match w.as_slice() {
        ["cargo", "install", t] | ["cargo", "install", "--locked", t] => *t,
        ["cargo", "install", t, "--locked"] => *t,
        _ => return None,
    };
    tools.iter().map(String::as_str).find(|x| *x == tool)
}

/// HCS-033: `(line, its text before the run key, tool)` for one step, or `None` if the step is not
/// replaceable: only `INSTALL_KEYS` on one level, no block scalar, a plain one-line `run:` without
/// comment that installs a listed tool.
fn install_step(
    lines: &[&str],
    scalar: &[bool],
    dash: usize,
    (a, b): (usize, usize),
    tools: &[String],
) -> Option<(usize, String, String)> {
    let first = body(lines[a]);
    let after = &first[dash + 1..];
    let col = dash + 1 + (after.len() - after.trim_start_matches(' ').len());
    let mut run = None;
    for k in a..b {
        if scalar[k] {
            return None;
        }
        if k > a && blank_or_comment(lines[k]) {
            continue;
        }
        let l = body(lines[k]);
        if k > a && indent(l) != col {
            return None; // nested mapping (`env:`, `with:`) or a continued plain scalar
        }
        let (key, value) = l.get(col..)?.split_once(':')?;
        if !INSTALL_KEYS.contains(&key) || !(value.is_empty() || value.starts_with(' ')) {
            return None;
        }
        if key == "run" {
            if run.is_some() || value.contains(" #") {
                return None;
            }
            run = Some((
                k,
                l[..col].to_string(),
                install_tool(value, tools)?.to_string(),
            ));
        }
    }
    run
}

fn install_plan(name: &str, text: &str, tools: &[String]) -> Vec<(usize, String, String)> {
    if crate::audit::is_release_workflow(name, text) {
        return Vec::new();
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let scalar = scalar_mask(&lines);
    if privileged(&lines, &scalar) {
        return Vec::new();
    }
    let mut at: Vec<(usize, String, String)> = steps_blocks(&lines, &scalar)
        .iter()
        .filter(|s| s.ubuntu) // HCS-035
        .flat_map(|s| {
            s.steps
                .iter()
                .filter_map(|&r| install_step(&lines, &scalar, s.dash, r, tools))
                .collect::<Vec<_>>()
        })
        .collect();
    at.sort();
    at
}

/// True if a step of the workflow could be replaced (HCS-033 detect).
pub fn install_missing(name: &str, text: &str, tools: &[String]) -> bool {
    !install_plan(name, text, tools).is_empty()
}

/// Replace the `run:` line of every replaceable `cargo install` step by a pinned install-action
/// step with `tool` and `fallback: none` (HCS-033). `None` if nothing changes.
pub fn replace_install(
    name: &str,
    text: &str,
    uses: &str,
    comment: Option<&str>,
    tools: &[String],
) -> Option<String> {
    let head = match comment {
        Some(c) => format!("uses: {uses} # {c}"),
        None => format!("uses: {uses}"),
    };
    let at = install_plan(name, text, tools)
        .into_iter()
        .map(|(line, lead, tool)| {
            let pad = " ".repeat(lead.len());
            let new = vec![
                format!("{lead}{head}"),
                format!("{pad}with:"),
                format!("{pad}  tool: {tool}"),
                format!("{pad}  fallback: none"),
            ];
            (line, new)
        })
        .collect();
    replace(text, at)
}

/// Replace whole lines by lines given without ending, at sorted line indexes. Each replaced line
/// keeps its own ending; the new lines use it too. `None` if `at` is empty.
fn replace(text: &str, at: Vec<(usize, Vec<String>)>) -> Option<String> {
    if at.is_empty() {
        return None;
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len() + at.len() * 120);
    let mut next = at.iter().peekable();
    for (i, l) in lines.iter().enumerate() {
        match next.peek() {
            Some((line, new)) if *line == i => {
                let end = &l[body(l).len()..];
                let nl = if end.is_empty() {
                    let ended = lines[..i].iter().rev().find(|x| x.ends_with('\n'));
                    if ended.is_some_and(|x| x.ends_with("\r\n")) {
                        "\r\n"
                    } else {
                        "\n"
                    }
                } else {
                    end
                };
                out.push_str(&new.join(nl));
                out.push_str(end);
                next.next();
            }
            _ => out.push_str(l),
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
        let rel = "name: release\non:\n  push:\n    tags: ['v*']\njobs:\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: cargo build --release\n";
        assert!(!missing("release.yml", rel, RC));
        assert_eq!(insert("release.yml", rel, RC, None), None);
        let no_checkout = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test\n";
        assert!(!missing("ci.yml", no_checkout, RC));
    }

    #[test]
    fn only_jobs_on_ubuntu_runners_are_edited_hcs035() {
        for (v, ok) in [
            ("ubuntu-latest", true),
            ("ubuntu-24.04 # pinned", true),
            ("\"ubuntu-22.04\"", true),
            ("'ubuntu-latest'", true),
            ("windows-latest", false),
            ("macos-latest", false),
            ("ubuntu-24.04-arm", false),
            ("${{ matrix.os }}", false),
            ("[self-hosted, linux]", false),
            ("", false),
        ] {
            assert_eq!(ubuntu_runner(v), ok, "{v}");
        }
        let job = |name: &str, os: &str| {
            format!(
                "  {name}:\n    runs-on: {os}\n    steps:\n      - uses: actions/checkout@v4\n      - run: cargo test\n"
            )
        };
        // A step and an input only reach the job on Ubuntu.
        let mixed = format!(
            "on: push\njobs:\n{}{}",
            job("lin", "ubuntu-latest"),
            job("win", "windows-latest")
        );
        let out = insert("ci.yml", &mixed, RC, None).unwrap();
        assert_eq!(out.matches(RC).count(), 1);
        assert!(out.find(RC).unwrap() < out.find("  win:").unwrap());
        // `runs-on` after `steps:` counts too; a matrix job is never edited.
        let after = "on: push\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@v4\n      - run: cargo test\n    runs-on: ubuntu-24.04\n";
        assert!(missing("ci.yml", after, RC));
        let matrix = job("m", "${{ matrix.os }}");
        assert!(!missing(
            "ci.yml",
            &format!("on: push\njobs:\n{matrix}"),
            RC
        ));
        // A workflow-level variable reaches every job: one cargo job off Ubuntu keeps it out.
        assert!(!env_missing("ci.yml", &mixed, "CARGO_PROFILE_DEV_DEBUG"));
        let lin = format!("on: push\njobs:\n{}", job("lin", "ubuntu-latest"));
        assert!(env_missing("ci.yml", &lin, "CARGO_PROFILE_DEV_DEBUG"));
    }

    #[test]
    fn scripts_and_mentions_are_not_structure() {
        // A `steps:` list inside a block scalar is script text; a mention in `run` is not `uses:`.
        let src = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: |\n          steps:\n            - uses: actions/checkout@v4\n            - run: cargo test\n          echo Swatinem/rust-cache\n      - run: cargo test\n";
        let out = insert("ci.yml", src, RC, None).unwrap();
        assert_eq!(out.matches(RC).count(), 1);
        assert!(out.contains(&format!(
            "      - uses: actions/checkout@v4\n      - uses: {RC}\n      - run: |"
        )));
    }

    #[test]
    fn mixed_line_endings_are_kept_byte_for_byte() {
        let src = "on: push\r\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\r\n      - run: cargo test\n\n\n";
        let out = insert("ci.yml", src, RC, None).unwrap();
        assert_eq!(out.replacen(&format!("      - uses: {RC}\r\n"), "", 1), src);
    }

    #[test]
    fn keeps_crlf_and_missing_final_newline() {
        let src = "on: push\r\njobs:\r\n  a:\r\n    runs-on: ubuntu-latest\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - run: cargo test";
        let out = insert("ci.yml", src, RC, None).unwrap();
        assert_eq!(
            out,
            format!(
                "on: push\r\njobs:\r\n  a:\r\n    runs-on: ubuntu-latest\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - uses: {RC}\r\n      - run: cargo test"
            )
        );
    }

    const NODE: &str = "on: [push]
jobs:
  a:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: node
        uses: actions/setup-node@v4
        with:
          node-version: 22 # lts
          # registry stays default

      - run: npm ci
  b:
    runs-on: ubuntu-latest
    steps:
    - uses: actions/checkout@v4
    - uses: actions/setup-node@v4
    - run: npm test
  c:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/setup-node@v4
      - uses: actions/checkout@v4
";

    #[test]
    fn adds_input_under_with_or_creates_with_hcs025() {
        let out = set_input("ci.yml", NODE, "actions/setup-node", "cache", "npm").unwrap();
        let want = NODE
            .replace(
                "          node-version: 22 # lts\n",
                "          node-version: 22 # lts\n          cache: npm\n",
            )
            .replace(
                "    - uses: actions/setup-node@v4\n    - run: npm test",
                "    - uses: actions/setup-node@v4\n      with:\n        cache: npm\n    - run: npm test",
            );
        assert_eq!(
            out, want,
            "job c has no checkout before setup-node: untouched"
        );
        assert!(input_missing("ci.yml", NODE, "actions/setup-node", "cache"));
        assert!(!input_missing(
            "ci.yml",
            &out,
            "actions/setup-node",
            "cache"
        ));
        assert_eq!(
            set_input("ci.yml", &out, "actions/setup-node", "cache", "npm"),
            None
        );
    }

    #[test]
    fn explicit_choices_flow_style_and_privileged_workflows_are_kept_hcs025() {
        let f = |w: &str| {
            format!(
                "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - uses: actions/setup-node@v4\n{w}"
            )
        };
        for w in [
            "        with:\n          cache: ''\n",
            "        with:\n          package-manager-cache: false\n",
            "        with:\n          cache-dependency-path: web/package-lock.json\n",
            "        with: { node-version: 22 }\n",
        ] {
            assert!(
                !input_missing("ci.yml", &f(w), "actions/setup-node", "cache"),
                "{w}"
            );
        }
        let prt = "on: pull_request_target\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - uses: actions/setup-node@v4\n";
        assert!(!input_missing("ci.yml", prt, "actions/setup-node", "cache"));
        let scripted = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: |\n          echo pull_request_target\n      - uses: actions/setup-node@v4\n";
        assert!(input_missing(
            "ci.yml",
            scripted,
            "actions/setup-node",
            "cache"
        ));
    }

    #[test]
    fn input_keeps_crlf_and_missing_final_newline() {
        let src = "on: push\r\njobs:\r\n  a:\r\n    runs-on: ubuntu-latest\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - uses: actions/setup-python@v5";
        let out = set_input("ci.yml", src, "actions/setup-python", "cache", "pip").unwrap();
        assert_eq!(
            out,
            format!("{src}\r\n        with:\r\n          cache: pip")
        );
    }

    #[test]
    fn workflow_env_added_once_and_existing_settings_kept_hcs026() {
        let with_env = "on: push\nenv:\n  RUST_LOG: info # keep\n\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: cargo test\n";
        let out = set_env("ci.yml", with_env, "CARGO_INCREMENTAL", "0").unwrap();
        assert_eq!(
            out,
            with_env.replace(
                "  RUST_LOG: info # keep\n",
                "  RUST_LOG: info # keep\n  CARGO_INCREMENTAL: \"0\"\n"
            )
        );
        assert!(!env_missing("ci.yml", &out, "CARGO_INCREMENTAL"));
        let no_env = "on: push\r\njobs:\r\n  a:\r\n    runs-on: ubuntu-latest\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - run: cargo build\r\n";
        let out = set_env("ci.yml", no_env, "CARGO_INCREMENTAL", "0").unwrap();
        assert_eq!(
            out,
            "on: push\r\nenv:\r\n  CARGO_INCREMENTAL: \"0\"\r\njobs:\r\n  a:\r\n    runs-on: ubuntu-latest\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - run: cargo build\r\n"
        );
        for kept in [
            "on: push\nenv: { A: 1 }\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo build\n",
            "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          echo CARGO_INCREMENTAL=1 >> $GITHUB_ENV\n          cargo build\n",
            "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm test\n",
        ] {
            assert!(!env_missing("ci.yml", kept, "CARGO_INCREMENTAL"), "{kept}");
        }
        let rel = "on:\n  push:\n    tags: ['v*']\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo build\n";
        assert!(!env_missing("release.yml", rel, "CARGO_INCREMENTAL"));
    }

    #[test]
    fn env_needs_checkout_in_every_cargo_job_and_privileged_is_untouched() {
        let mixed = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: cargo build\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo install typos-cli\n";
        assert!(!env_missing("ci.yml", mixed, "RUSTC_WRAPPER"));
        let prt = "on: pull_request_target\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: cargo build\n";
        assert!(!env_missing("ci.yml", prt, "RUSTC_WRAPPER"));
        assert!(
            !missing("ci.yml", prt, RC),
            "no cache step in privileged workflows"
        );
        assert!(uses_anywhere(CI, "actions/checkout"));
        assert!(!uses_anywhere(CI, "Swatinem/rust-cache"));
    }

    const IA: &str = "taiki-e/install-action@8ec25d6ca4de8cb6c8261af8377a9b9bab4fa112";

    fn tools() -> Vec<String> {
        ["cargo-audit", "cross"].map(String::from).to_vec()
    }

    #[test]
    fn replaces_only_plain_cargo_install_steps_and_keeps_every_other_byte_hcs033() {
        let ci = "on: [push]\r\njobs:\r\n  audit:\r\n    runs-on: ubuntu-latest\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - name: Install\r\n        if: github.event_name == 'push'\r\n        run: cargo install cargo-audit --locked\r\n      -   run: \"cargo install --locked cross\"\r\n          name: x\r\n      - run: cargo audit\r\n";
        assert!(install_missing("ci.yml", ci, &tools()));
        let out = replace_install("ci.yml", ci, IA, Some("v2.91.5"), &tools()).unwrap();
        assert_eq!(
            out,
            "on: [push]\r\njobs:\r\n  audit:\r\n    runs-on: ubuntu-latest\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - name: Install\r\n        if: github.event_name == 'push'\r\n        uses: taiki-e/install-action@8ec25d6ca4de8cb6c8261af8377a9b9bab4fa112 # v2.91.5\r\n        with:\r\n          tool: cargo-audit\r\n          fallback: none\r\n      -   uses: taiki-e/install-action@8ec25d6ca4de8cb6c8261af8377a9b9bab4fa112 # v2.91.5\r\n          with:\r\n            tool: cross\r\n            fallback: none\r\n          name: x\r\n      - run: cargo audit\r\n"
        );
        // Idempotent: nothing left to replace.
        assert!(!install_missing("ci.yml", &out, &tools()));
        assert_eq!(
            replace_install("ci.yml", &out, IA, Some("v2.91.5"), &tools()),
            None
        );
        // A last line without ending stays without one.
        let tail =
            "jobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo install cross";
        assert_eq!(
            replace_install("ci.yml", tail, IA, None, &tools()).unwrap(),
            format!(
                "jobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: {IA}\n        with:\n          tool: cross\n          fallback: none"
            )
        );
    }

    #[test]
    fn never_replaces_another_form_a_release_or_a_privileged_workflow_hcs033() {
        let step = |s: &str| {
            format!(
                "on: [push]\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n{s}"
            )
        };
        for s in [
            "      - run: cargo install cargo-audit --git https://github.com/rustsec/rustsec\n",
            "      - run: cargo install --path .\n",
            "      - run: cargo install cargo-audit --version 0.21.0\n",
            "      - run: cargo install cargo-audit --force\n",
            "      - run: cargo install cargo-audit cross\n",
            "      - run: cargo install cargo-audit && cargo audit\n",
            "      - run: cargo install cargo-audit # security\n",
            "      - run: cargo install cargo-deb\n",
            "      - run: \"cargo install cargo-audit\n",
            "      - run: |\n          cargo install cargo-audit\n",
            "      - run: cargo install\n          cargo-audit\n",
            "      - run: cargo install cargo-audit\n        env:\n          RUSTFLAGS: -Dwarnings\n",
            "      - run: cargo install cargo-audit\n        working-directory: tools\n",
            "      - run: cargo install cargo-audit\n        shell: bash\n",
            "      - {run: cargo install cargo-audit}\n",
        ] {
            let w = step(s);
            assert!(!install_missing("ci.yml", &w, &tools()), "{s}");
            assert_eq!(
                replace_install("ci.yml", &w, IA, None, &tools()),
                None,
                "{s}"
            );
        }
        let plain = step("      - run: cargo install cargo-audit\n");
        assert!(install_missing("ci.yml", &plain, &tools()));
        assert!(!install_missing("release.yml", &plain, &tools()));
        let tagged = plain.replace("on: [push]", "on:\n  push:\n    tags: [\"v*\"]");
        assert!(!install_missing("ci.yml", &tagged, &tools()));
        let privileged = plain.replace("on: [push]", "on: [pull_request_target]");
        assert!(!install_missing("ci.yml", &privileged, &tools()));
    }
}
