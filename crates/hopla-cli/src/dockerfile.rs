//! HCS-034: cargo-chef for the root `Dockerfile`. Line-based: the file is edited only in the strict
//! form the rule describes, and every other byte is kept.

use std::fs;
use std::path::Path;

/// The only Dockerfile HCS-034 edits, relative to the project root.
pub const FILE: &str = "Dockerfile";

/// One instruction: its first and last line (continuations included), keyword and arguments.
struct Ins {
    first: usize,
    last: usize,
    kw: String,
    args: String,
}

fn content(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

fn is_comment_or_blank(line: &str) -> bool {
    let t = content(line).trim_start();
    t.is_empty() || t.starts_with('#')
}

/// Instructions of the file, with `\` line continuations; comment lines inside one are skipped.
fn instructions(lines: &[&str]) -> Vec<Ins> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if is_comment_or_blank(lines[i]) {
            i += 1;
            continue;
        }
        let first = i;
        let mut text = String::new();
        loop {
            let c = content(lines[i]);
            if !(i > first && is_comment_or_blank(lines[i])) {
                match c.trim_end().strip_suffix('\\') {
                    Some(head) => {
                        text.push_str(head);
                        text.push(' ');
                    }
                    None => {
                        text.push_str(c);
                        break;
                    }
                }
            }
            if i + 1 >= lines.len() {
                break;
            }
            i += 1;
        }
        let t = text.trim_start();
        let (kw, args) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
        out.push(Ins {
            first,
            last: i,
            kw: kw.to_ascii_uppercase(),
            args: args.trim().to_string(),
        });
        i += 1;
    }
    out
}

/// A parser directive `# escape=…` before the first instruction (it changes the continuation character).
fn escape_directive(lines: &[&str]) -> bool {
    for l in lines {
        let t = content(l).trim();
        let Some(rest) = t.strip_prefix('#') else {
            return false;
        };
        let rest = rest.trim_start().to_ascii_lowercase();
        if rest
            .strip_prefix("escape")
            .is_some_and(|r| r.trim_start().starts_with('='))
        {
            return true;
        }
    }
    false
}

/// `rust` or `docker.io/library/rust`, an optional `:<tag>` (letters, digits, `._-`, or a `${NAME}`
/// build argument), an optional `@sha256:<64 hex>`.
fn rust_image(image: &str) -> bool {
    let (name_tag, digest) = match image.split_once('@') {
        Some((n, d)) => (n, Some(d)),
        None => (image, None),
    };
    if let Some(d) = digest {
        let ok = d
            .strip_prefix("sha256:")
            .is_some_and(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()));
        if !ok {
            return false;
        }
    }
    let (name, tag) = match name_tag.split_once(':') {
        Some((n, t)) => (n, Some(t)),
        None => (name_tag, None),
    };
    if name != "rust" && name != "docker.io/library/rust" {
        return false;
    }
    tag.is_none_or(|t| {
        !t.is_empty()
            && t.len() <= 128
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-${}".contains(c))
    })
}

fn stage_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// `cargo build` followed only by `--release`, `--locked` or `--bin <name>`. Returns the flags the
/// dependency build must share: `--release` (same profile) and `--locked` (same lock check).
fn plain_build(args: &str) -> Option<(bool, bool)> {
    let mut t = args.split_whitespace();
    if t.next() != Some("cargo") || t.next() != Some("build") {
        return None;
    }
    let mut release = false;
    let mut locked = false;
    while let Some(a) = t.next() {
        match a {
            "--release" => release = true,
            "--locked" => locked = true,
            "--bin" => {
                if !t.next().is_some_and(stage_name) {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some((release, locked))
}

/// What the rewrite needs, once the file is known to be eligible.
#[derive(Debug, PartialEq)]
struct Plan {
    /// Line of the build stage's `FROM`.
    from: usize,
    /// First line of its `COPY . .`.
    copy: usize,
    image: String,
    name: Option<String>,
    workdir: String,
    release: bool,
    locked: bool,
}

/// HCS-034 eligibility: the plan, or the condition that fails, in words for `audit`.
fn plan(text: &str) -> Result<Plan, &'static str> {
    if text.contains("cargo chef") {
        return Err("it already uses cargo-chef");
    }
    if text.contains("--mount=type=cache") {
        return Err("it already caches with --mount=type=cache");
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if escape_directive(&lines) {
        return Err("it sets an escape parser directive");
    }
    let ins = instructions(&lines);
    if ins.iter().any(|i| i.args.contains("<<")) {
        return Err("it uses a heredoc");
    }
    for i in &ins {
        for tok in i.args.split(|c: char| c.is_whitespace() || c == ',') {
            let tok = tok.to_ascii_lowercase();
            let from = tok
                .strip_prefix("--from=")
                .or_else(|| tok.strip_prefix("from="));
            if let Some(f) = from {
                if !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()) {
                    return Err("an instruction refers to a stage by number");
                }
                if f == "chef" || f == "planner" {
                    return Err("a stage or image is already named chef or planner");
                }
            }
        }
        if i.kw == "FROM" {
            let lower = i.args.to_ascii_lowercase();
            let t: Vec<&str> = lower.split_whitespace().collect();
            if t.iter().any(|x| *x == "chef" || *x == "planner") {
                return Err("a stage or image is already named chef or planner");
            }
        }
    }
    // Stages: from one FROM to the next.
    let starts: Vec<usize> = (0..ins.len()).filter(|&k| ins[k].kw == "FROM").collect();
    let runs_build = |k: usize| ins[k].kw == "RUN" && ins[k].args.contains("cargo build");
    let stages: Vec<(usize, usize)> = starts
        .iter()
        .enumerate()
        .map(|(n, &s)| (s, starts.get(n + 1).copied().unwrap_or(ins.len())))
        .collect();
    let building: Vec<&(usize, usize)> = stages
        .iter()
        .filter(|(s, e)| (*s..*e).any(runs_build))
        .collect();
    let &(s, e) = match building.as_slice() {
        [one] => *one,
        [] => return Err("no stage runs cargo build"),
        _ => return Err("several stages run cargo build"),
    };
    let builds: Vec<usize> = (s..e).filter(|&k| runs_build(k)).collect();
    let [b] = builds.as_slice() else {
        return Err("its build stage runs cargo build more than once");
    };
    let b = *b;
    let (release, locked) = match plain_build(&ins[b].args) {
        Some(r) if ins[b].first == ins[b].last => r,
        _ => {
            return Err(
                "the build is not a one-line RUN cargo build with only --release, --locked or --bin <name>",
            );
        }
    };
    let from = &ins[s];
    let t: Vec<&str> = from.args.split_whitespace().collect();
    let (image, name) = match t.as_slice() {
        [img] => (*img, None),
        [img, kw, n] if kw.eq_ignore_ascii_case("as") && stage_name(n) => (*img, Some(*n)),
        _ => return Err("its build stage does not start with FROM rust[:tag] [AS name]"),
    };
    if from.first != from.last || !rust_image(image) {
        return Err("its build stage does not start with FROM rust[:tag] [AS name]");
    }
    // `instructions` skips blank and comment lines: the one before the build is the previous entry.
    let c = b - 1;
    if c <= s || ins[c].kw != "COPY" || ins[c].args.split_whitespace().ne([".", "."]) {
        return Err("the instruction before the build is not COPY . .");
    }
    let prelude = &ins[s + 1..c];
    if prelude.iter().any(|i| i.first != i.last) {
        return Err("an instruction before COPY . . spans several lines");
    }
    if prelude.iter().any(|i| i.kw == "ARG") {
        return Err("its build stage declares ARG before COPY . .");
    }
    if prelude.iter().any(|i| i.kw == "USER") {
        return Err("its build stage sets USER before COPY . .");
    }
    let Some(wd) = prelude.iter().rev().find(|i| i.kw == "WORKDIR") else {
        return Err("its build stage has no WORKDIR before COPY . .");
    };
    let w = wd.args.as_str();
    if !w.starts_with('/') || w.contains(['$', '"', '\'', ' ', '\t']) {
        return Err("its WORKDIR is not an absolute path without variables");
    }
    Ok(Plan {
        from: from.first,
        copy: ins[c].first,
        image: image.to_string(),
        name: name.map(str::to_string),
        workdir: w.to_string(),
        release,
        locked,
    })
}

/// Why the root Dockerfile is not eligible, or `None` if it is.
pub fn refusal(text: &str) -> Option<&'static str> {
    plan(text).err()
}

/// The root `Dockerfile` exists as a regular file (never through a link) and is eligible.
pub fn eligible(root: &Path) -> bool {
    let p = root.join(FILE);
    fs::symlink_metadata(&p).is_ok_and(|m| m.is_file())
        && fs::read_to_string(&p).is_ok_and(|t| plan(&t).is_ok())
}

/// The rewritten file, or `None` when it is not eligible (so a second apply changes nothing).
pub fn chef(text: &str, version: &str) -> Option<String> {
    let p = plan(text).ok()?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let nl = if lines[p.from].ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = String::with_capacity(text.len() + 512);
    lines[..p.from].iter().for_each(|l| out.push_str(l));
    out.push_str(&format!(
        "FROM {} AS chef{nl}RUN cargo install --locked cargo-chef --version {version}{nl}",
        p.image
    ));
    lines[p.from + 1..p.copy]
        .iter()
        .for_each(|l| out.push_str(l));
    if !content(lines[p.copy - 1]).trim().is_empty() {
        out.push_str(nl);
    }
    out.push_str(&format!(
        "FROM chef AS planner{nl}COPY . .{nl}RUN cargo chef prepare --recipe-path recipe.json{nl}{nl}"
    ));
    let name = p.name.map(|n| format!(" AS {n}")).unwrap_or_default();
    let flags = match (p.release, p.locked) {
        (true, true) => " --release --locked",
        (true, false) => " --release",
        (false, true) => " --locked",
        (false, false) => "",
    };
    out.push_str(&format!(
        "FROM chef{name}{nl}COPY --from=planner {}/recipe.json recipe.json{nl}RUN cargo chef cook{flags} --recipe-path recipe.json{nl}",
        p.workdir.trim_end_matches('/')
    ));
    lines[p.copy..].iter().for_each(|l| out.push_str(l));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC: &str = "\
FROM rust:1.85 AS builder
WORKDIR /app
RUN apt-get update && apt-get install -y pkg-config
COPY . .
RUN cargo build --release --locked --bin app

FROM debian:bookworm-slim
COPY --from=builder /app/target/release/app /usr/local/bin/app
CMD [\"app\"]
";

    #[test]
    fn rewrites_the_build_stage_and_keeps_every_other_byte_hcs034() {
        let out = chef(BASIC, "0.1.78").unwrap();
        assert_eq!(
            out,
            "\
FROM rust:1.85 AS chef
RUN cargo install --locked cargo-chef --version 0.1.78
WORKDIR /app
RUN apt-get update && apt-get install -y pkg-config

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --locked --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --bin app

FROM debian:bookworm-slim
COPY --from=builder /app/target/release/app /usr/local/bin/app
CMD [\"app\"]
"
        );
        // Applied: no longer eligible, so a second apply changes nothing.
        assert_eq!(refusal(&out), Some("it already uses cargo-chef"));
        assert_eq!(chef(&out, "0.1.78"), None);
    }

    #[test]
    fn docker_ci_benchmark_measures_exactly_what_apply_writes_hcs034() {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/benchmark/docker/"
        );
        let naive = fs::read_to_string(format!("{dir}naive.Dockerfile")).unwrap();
        let chef_file = fs::read_to_string(format!("{dir}chef.Dockerfile")).unwrap();
        let recipe: crate::recipe::Recipe = toml::from_str(include_str!(
            "../../../catalog/recipes/rust-docker-cargo-chef.toml"
        ))
        .unwrap();
        let version = &recipe.apply[0].dockerfile_chef.as_ref().unwrap().version;
        // Each file keeps its own header comment; everything after it must match byte for byte.
        let body = |t: &str| {
            t.lines()
                .skip_while(|l| l.starts_with('#'))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(body(&chef(&naive, version).unwrap()), body(&chef_file));
    }

    #[test]
    fn unnamed_debug_stage_crlf_and_comments_hcs034() {
        let src = "ARG V=1.85\r\nFROM rust:${V}-slim\r\n# deps\r\nWORKDIR /src/\r\nCOPY . .\r\n# build\r\nRUN cargo build\r\n";
        let out = chef(src, "0.1.78").unwrap();
        assert_eq!(
            out,
            "ARG V=1.85\r\nFROM rust:${V}-slim AS chef\r\nRUN cargo install --locked cargo-chef --version 0.1.78\r\n# deps\r\nWORKDIR /src/\r\n\r\nFROM chef AS planner\r\nCOPY . .\r\nRUN cargo chef prepare --recipe-path recipe.json\r\n\r\nFROM chef\r\nCOPY --from=planner /src/recipe.json recipe.json\r\nRUN cargo chef cook --recipe-path recipe.json\r\nCOPY . .\r\n# build\r\nRUN cargo build\r\n"
        );
    }

    #[test]
    fn says_which_condition_fails_hcs034() {
        let cases = [
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nRUN cargo build --features x\n",
                "the build is not a one-line RUN cargo build with only --release, --locked or --bin <name>",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nRUN cargo build \\\n  --release\n",
                "the build is not a one-line RUN cargo build with only --release, --locked or --bin <name>",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nRUN cargo build && cargo test\n",
                "the build is not a one-line RUN cargo build with only --release, --locked or --bin <name>",
            ),
            (
                "FROM node\nWORKDIR /a\nCOPY . .\nRUN cargo build\n",
                "its build stage does not start with FROM rust[:tag] [AS name]",
            ),
            (
                "FROM --platform=$BUILDPLATFORM rust\nWORKDIR /a\nCOPY . .\nRUN cargo build\n",
                "its build stage does not start with FROM rust[:tag] [AS name]",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY src src\nRUN cargo build\n",
                "the instruction before the build is not COPY . .",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nENV X=1\nRUN cargo build\n",
                "the instruction before the build is not COPY . .",
            ),
            (
                "FROM rust\nARG X\nWORKDIR /a\nCOPY . .\nRUN cargo build\n",
                "its build stage declares ARG before COPY . .",
            ),
            (
                "FROM rust\nUSER app\nWORKDIR /a\nCOPY . .\nRUN cargo build\n",
                "its build stage sets USER before COPY . .",
            ),
            (
                "FROM rust\nRUN apt-get update \\\n && apt-get install -y x\nWORKDIR /a\nCOPY . .\nRUN cargo build\n",
                "an instruction before COPY . . spans several lines",
            ),
            (
                "FROM rust\nCOPY . .\nRUN cargo build\n",
                "its build stage has no WORKDIR before COPY . .",
            ),
            (
                "FROM rust\nWORKDIR $HOME/a\nCOPY . .\nRUN cargo build\n",
                "its WORKDIR is not an absolute path without variables",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nRUN cargo build\nFROM debian\nCOPY --from=0 /a/target /t\n",
                "an instruction refers to a stage by number",
            ),
            (
                "FROM rust AS chef\nWORKDIR /a\nCOPY . .\nRUN cargo build\n",
                "a stage or image is already named chef or planner",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nRUN cargo build\nFROM rust\nWORKDIR /b\nCOPY . .\nRUN cargo build\n",
                "several stages run cargo build",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nRUN cargo build\nRUN cargo build --release\n",
                "its build stage runs cargo build more than once",
            ),
            (
                "# escape=`\nFROM rust\nWORKDIR /a\nCOPY . .\nRUN cargo build\n",
                "it sets an escape parser directive",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nRUN <<EOF\ncargo build\nEOF\n",
                "it uses a heredoc",
            ),
            (
                "FROM rust\nWORKDIR /a\nCOPY . .\nRUN --mount=type=cache,target=/a/target cargo build\n",
                "it already caches with --mount=type=cache",
            ),
            ("FROM debian\nRUN true\n", "no stage runs cargo build"),
        ];
        for (src, why) in cases {
            assert_eq!(refusal(src), Some(why), "{src}");
            assert_eq!(chef(src, "0.1.78"), None, "{src}");
        }
    }

    #[test]
    fn accepts_official_rust_image_forms_only_hcs034() {
        for ok in [
            "rust",
            "rust:1.85",
            "rust:1-slim-bookworm",
            "docker.io/library/rust:1.85",
            "rust:${RUST_VERSION}",
            "rust@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        ] {
            assert!(rust_image(ok), "{ok}");
        }
        for bad in [
            "rusty",
            "ghcr.io/x/rust:1",
            "rust:",
            "rust@sha256:00",
            "lukemathwalker/cargo-chef:latest-rust-1",
        ] {
            assert!(!rust_image(bad), "{bad}");
        }
    }
}
