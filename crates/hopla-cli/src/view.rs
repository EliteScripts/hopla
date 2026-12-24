//! Terminal views: the audit as a short to-do list, and the Cargo projects of a folder.
//! Colour only on a terminal: anstream strips it when piped and honours NO_COLOR.

use crate::audit::{self, Report, Severity};
use crate::catalog::Catalog;
use crate::evidence::Status;
use crate::report::{self, Gain};
use anstyle::{AnsiColor, Color, Style};
use anyhow::Result;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

const B: Style = Style::new().bold();
const DIM: Style = Style::new().dimmed();
const GOOD: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Green)));
const MAYBE: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Yellow)));
const BAD: Style = Style::new()
    .fg_color(Some(Color::Ansi(AnsiColor::Red)))
    .bold();

/// Folders never searched for projects.
const SKIP: [&str; 2] = ["target", "node_modules"];
/// How deep `hopla projects` looks under the folder.
const DEPTH: usize = 4;

/// One recipe to try on this project: tested or verified, its detect holds here.
pub struct Todo {
    pub id: String,
    pub verified: bool,
    pub title: String,
    pub why: Option<String>,
    pub gain: Option<Gain>,
    /// Tools the recipe requires that are not in PATH: `apply --yes` refuses until they are (HCS-031).
    pub missing: Vec<String>,
    /// What the change costs besides build time (HCS-008).
    pub tradeoffs: Vec<crate::recipe::Tradeoff>,
}

fn missing_tools(r: &crate::recipe::Recipe) -> Vec<String> {
    r.requires
        .iter()
        .filter(|t| !crate::check::in_path(t))
        .cloned()
        .collect()
}

/// A review found a defect (HCS-052): the recipe is shown as blocked, never as something to do.
pub fn blocked(cat: &Catalog, e: &crate::catalog::Entry, today: &str) -> bool {
    cat.block(e, today).is_some()
}

pub fn todos(r: &Report, cat: &Catalog, root: &Path, today: &str) -> Result<Vec<Todo>> {
    let usable = |s: Status| matches!(s, Status::Tested | Status::Verified);
    let rustc = crate::recipe::project_rustc(root);
    let mut out = Vec::new();
    for f in &r.findings {
        let Some(e) = f.recipe.and_then(|id| cat.get(id).ok()) else {
            continue;
        };
        if e.recipe.not_offered(std::env::consts::OS, rustc).is_some() {
            continue; // HCS-006/007
        }
        let s = cat.assess(e, today).status;
        if usable(s) && !blocked(cat, e, today) && !out.iter().any(|t: &Todo| t.id == e.recipe.id) {
            out.push(Todo {
                id: e.recipe.id.clone(),
                verified: s == Status::Verified,
                title: f.title.clone(),
                why: Some(f.evidence.clone()),
                gain: report::best(cat, &e.recipe),
                missing: missing_tools(&e.recipe),
                tradeoffs: e.recipe.tradeoffs.clone(),
            });
        }
    }
    // Catalog recipes whose detect holds here and that no finding named.
    for a in report::applicable(cat, root, today)? {
        if out.iter().any(|t| t.id == a.id) || !matches!(a.status.as_str(), "tested" | "verified") {
            continue;
        }
        let e = cat.get(&a.id)?;
        if blocked(cat, e, today) {
            continue;
        }
        out.push(Todo {
            verified: a.status == "verified",
            title: a.title,
            why: None,
            gain: report::best(cat, &e.recipe),
            missing: missing_tools(&e.recipe),
            tradeoffs: e.recipe.tradeoffs.clone(),
            id: a.id,
        });
    }
    // Verified first, then the larger best gain.
    out.sort_by(|a, b| {
        let g = |t: &Todo| t.gain.as_ref().map_or(f64::INFINITY, |g| g.pct);
        b.verified.cmp(&a.verified).then(g(a).total_cmp(&g(b)))
    });
    Ok(out)
}

fn name_of(project: &str) -> &str {
    Path::new(project)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(project)
}

/// The audit as text: warnings, then what to do (verified first), then plain facts.
pub fn audit(r: &Report, cat: Option<&Catalog>, root: &Path, today: &str) -> Result<()> {
    let todo = match cat {
        Some(c) => todos(r, c, root, today)?,
        None => Vec::new(),
    };
    let name = package_name(Path::new(&r.project)).unwrap_or_else(|| name_of(&r.project).into());
    anstream::println!("{B}{name}{B:#}  {DIM}{}{DIM:#}", r.project);
    let members = match r.workspace_members {
        0 => String::new(),
        1 => ", workspace of 1 member".into(),
        n => format!(", workspace of {n} members"),
    };
    anstream::println!(
        "{DIM}{}{members}{DIM:#}",
        r.rustc.as_deref().unwrap_or("rustc not found")
    );

    let of = |s: Severity| r.findings.iter().filter(move |f| f.severity == s);
    let warnings: Vec<_> = of(Severity::Warning).collect();
    if !warnings.is_empty() {
        anstream::println!("\n{BAD}Warnings{BAD:#}");
        for f in warnings {
            anstream::println!("  {BAD}!{BAD:#} {}", f.title);
            anstream::println!("    {DIM}{}{DIM:#}", f.evidence);
        }
    }

    if todo.is_empty() {
        anstream::println!(
            "\n{GOOD}Nothing to do{GOOD:#}: no tested or verified recipe applies here."
        );
    } else {
        anstream::println!(
            "\n{B}To do{B:#} {DIM}({} recipes, verified first){DIM:#}",
            todo.len()
        );
        let w = todo.iter().map(|t| t.id.len()).max().unwrap_or(0);
        for (i, t) in todo.iter().enumerate() {
            let (st, word) = if t.verified {
                (GOOD, "verified")
            } else {
                (MAYBE, "tested")
            };
            let gain = t
                .gain
                .as_ref()
                .map_or(format!("{DIM}gain not measured yet{DIM:#}"), |g| {
                    let p = format!("{:+.1} %", g.pct);
                    format!(
                        "{}{p:>8}{:#}  {DIM}best: {}, {}; significant in {} of {}{DIM:#}",
                        st.bold(),
                        st.bold(),
                        g.project,
                        g.scenario,
                        g.proven,
                        g.measured
                    )
                });
            anstream::println!(
                "  {:>2}. {B}{:<w$}{B:#}  {st}{word:<8}{st:#}{gain}",
                i + 1,
                t.id
            );
            anstream::println!("      {}", t.title);
            if let Some(why) = &t.why {
                anstream::println!("      {DIM}{why}{DIM:#}");
            }
            for c in &t.tradeoffs {
                anstream::println!("      {MAYBE}cost: {}{MAYBE:#}", c.text());
            }
            if !t.missing.is_empty() {
                anstream::println!(
                    "      {MAYBE}needs {} (not installed): install it before applying{MAYBE:#}",
                    t.missing.join(", ")
                );
            }
        }
    }

    // Suggestions with no usable recipe yet, and plain facts.
    let notes: Vec<_> = of(Severity::Suggestion)
        .filter(|f| !todo.iter().any(|t| Some(t.id.as_str()) == f.recipe))
        .chain(of(Severity::Info))
        .collect();
    // Blocked recipes that apply here and that no finding names: shown too, never hidden.
    let blocked_here: Vec<(String, String)> = match cat {
        Some(c) => report::applicable(c, root, today)?
            .into_iter()
            .filter(|a| !r.findings.iter().any(|f| f.recipe == Some(a.id.as_str())))
            .filter(|a| c.get(&a.id).is_ok_and(|e| blocked(c, e, today)))
            .map(|a| (a.id, a.title))
            .collect(),
        None => Vec::new(),
    };
    if !notes.is_empty() || !blocked_here.is_empty() {
        anstream::println!("\n{B}Info{B:#}");
        for (id, title) in &blocked_here {
            anstream::println!(
                "  - {title} (recipe {id}: blocked by a review, see `hopla catalog status`)"
            );
        }
        for f in notes {
            // A recipe of the catalog not tested yet; backlog ids are not shown.
            let recipe = f
                .recipe
                .zip(cat)
                .and_then(|(id, c)| {
                    let e = c.get(id).ok()?;
                    let s = if blocked(c, e, today) {
                        "blocked by a review, see `hopla catalog status`".to_string()
                    } else {
                        format!("{:?}", c.assess(e, today).status).to_lowercase()
                    };
                    Some(format!(" (recipe {id}: {s})"))
                })
                .unwrap_or_default();
            anstream::println!("  - {}{recipe}", f.title);
            anstream::println!("    {DIM}{}{DIM:#}", f.evidence);
        }
    }

    if !todo.is_empty() {
        // Commands run from elsewhere (e.g. from `hopla projects`) need the project's path.
        let here = std::env::current_dir().and_then(|d| d.canonicalize()).ok();
        let at = match root.canonicalize().ok() {
            Some(r) if Some(&r) != here.as_ref() => format!(" --path {}", r.display()),
            _ => String::new(),
        };
        let (compare, apply) = (
            format!("hopla compare{at}"),
            format!("hopla apply <recipe>{at}"),
        );
        let w = apply.len();
        anstream::eprintln!("\n{B}Next{B:#}");
        anstream::eprintln!(
            "  {compare:<w$}  {DIM}measures these recipes on this project, writes nothing{DIM:#}"
        );
        anstream::eprintln!(
            "  {apply:<w$}  {DIM}shows the diff, writes nothing; --yes keeps it, hopla rollback <recipe>{at} undoes it{DIM:#}"
        );
        if todo.iter().any(|t| !t.verified) {
            anstream::eprintln!(
                "  {DIM}tested recipes: gain not proven yet, add --allow-unproven to use them{DIM:#}"
            );
        }
        anstream::eprintln!("  {DIM}more: hopla audit --report, hopla mcp, hopla help{DIM:#}");
    }
    Ok(())
}

/// Cargo projects under `dir`: a folder with a Cargo.toml is a project, and its own
/// sub-folders (members, examples) are not searched. Hidden folders, target and node_modules
/// are skipped; symlinks are not followed.
pub fn find_projects(dir: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if d.join("Cargo.toml").is_file() {
            out.push(d.to_path_buf());
            return;
        }
        if depth == 0 {
            return;
        }
        let mut subs: Vec<PathBuf> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter(|e| {
                let n = e.file_name();
                let n = n.to_string_lossy();
                !n.starts_with('.') && !SKIP.contains(&n.as_ref())
            })
            .map(|e| e.path())
            .collect();
        subs.sort();
        for s in subs {
            walk(&s, depth - 1, out);
        }
    }
    let mut out = Vec::new();
    walk(dir, DEPTH, &mut out);
    out
}

fn package_name(p: &Path) -> Option<String> {
    let text = std::fs::read_to_string(p.join("Cargo.toml")).ok()?;
    let v: toml::Value = toml::from_str(&text).ok()?;
    v.get("package")?.get("name")?.as_str().map(String::from)
}

/// Lists the projects under `dir` with what each has to do; on a terminal, audits the one picked.
pub fn projects(dir: &Path, cat: &Catalog, today: &str) -> Result<()> {
    let dir = std::fs::canonicalize(dir)?;
    let list = find_projects(&dir);
    if list.is_empty() {
        anstream::println!(
            "No Cargo project in {} ({DEPTH} levels searched). Give the folder that holds your projects: hopla projects <dir>, or set HOPLA_PROJECTS.",
            dir.display()
        );
        return Ok(());
    }
    anstream::println!(
        "{B}Cargo projects in {}{B:#} {DIM}({}){DIM:#}\n",
        dir.display(),
        list.len()
    );
    let names: Vec<String> = list
        .iter()
        .map(|p| package_name(p).unwrap_or_else(|| name_of(&p.to_string_lossy()).to_string()))
        .collect();
    let w = names.iter().map(String::len).max().unwrap_or(0);
    for (i, (p, name)) in list.iter().zip(&names).enumerate() {
        let state = match audit::run(p, false).and_then(|r| todos(&r, cat, p, today)) {
            Ok(t) if t.is_empty() => format!("{GOOD}{:<14}{GOOD:#}", "nothing to do"),
            Ok(t) => format!("{MAYBE}{:<14}{MAYBE:#}", format!("{} to do", t.len())),
            Err(e) => format!("{BAD}{:<14}{BAD:#} {e:#}", "error"),
        };
        let rel = p.strip_prefix(&dir).unwrap_or(p).display().to_string();
        let rel = if rel.is_empty() { ".".into() } else { rel };
        anstream::println!(
            "  {:>2}. {B}{name:<w$}{B:#}  {state}  {DIM}{rel}{DIM:#}",
            i + 1
        );
    }
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        anstream::eprintln!("\n{DIM}Audit one: hopla audit <path>{DIM:#}");
        return Ok(());
    }
    let mut line = String::new();
    loop {
        anstream::eprint!("\nAudit which project? Number, or Enter to quit: ");
        std::io::stderr().flush()?;
        line.clear();
        if std::io::stdin().lock().read_line(&mut line)? == 0 {
            return Ok(());
        }
        let pick = line.trim();
        if pick.is_empty() {
            return Ok(());
        }
        match pick.parse::<usize>() {
            Ok(n) if (1..=list.len()).contains(&n) => {
                let p = &list[n - 1];
                println!();
                audit(&audit::run(p, true)?, Some(cat), p, today)?;
            }
            _ => anstream::eprintln!("Type a number from 1 to {}.", list.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_project_roots_only_and_skips_hidden_target_and_deep_folders() {
        let d = std::env::temp_dir().join(format!("hopla-projects-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let mk = |p: &str| {
            fs::create_dir_all(d.join(p)).unwrap();
            fs::write(d.join(p).join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        };
        mk("a");
        mk("a/member"); // inside a project: not listed
        mk("group/b");
        mk(".hidden/c");
        mk("target/d");
        mk("node_modules/e");
        mk("1/2/3/4/f"); // 5 levels down: beyond DEPTH
        mk("1/2/3/g");
        let got: Vec<String> = find_projects(&d)
            .iter()
            .map(|p| {
                let rel = p.strip_prefix(&d).unwrap();
                let parts: Vec<_> = rel.iter().map(|c| c.to_string_lossy()).collect();
                parts.join("/")
            })
            .collect();
        assert_eq!(got, ["1/2/3/g", "a", "group/b"]);
        fs::remove_dir_all(&d).unwrap();
    }
}
