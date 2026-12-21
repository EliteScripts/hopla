//! Embeds the catalog (recipes, sources allowlist, reference projects, evidence, index) in the
//! binary, so an installed `hopla` works anywhere without a checkout. Fixtures are not embedded.
//! Premium recipes (`catalog/premium.toml`) and their evidence are left out (HCS-080), and so is
//! index.json: it would list them, and nothing reads it at run time.
use std::{env, fs, path::Path};

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(root, &p, out);
        } else if matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("toml" | "json")
        ) {
            out.push(
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../catalog");
    let root = root.canonicalize().expect("catalog/ next to the workspace");
    println!("cargo:rerun-if-changed={}", root.display());
    // `"<id>" = "<date>"` lines; ids are plain tokens (HCS-001), so no TOML parser is needed.
    let premium_file = root.join("premium.toml");
    println!("cargo:rerun-if-changed={}", premium_file.display());
    let premium: Vec<String> = fs::read_to_string(&premium_file)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            l.split('=')
                .next()
                .unwrap()
                .trim()
                .trim_matches('"')
                .to_string()
        })
        .collect();
    let mut files = Vec::new();
    for sub in ["recipes", "evidence", "benchmarks"] {
        walk(&root, &root.join(sub), &mut files);
        println!("cargo:rerun-if-changed={}", root.join(sub).display());
    }
    files.retain(|f| {
        !premium.iter().any(|id| {
            *f == format!("recipes/{id}.toml") || f.starts_with(&format!("evidence/{id}/"))
        })
    });
    if root.join("official-sources.toml").is_file() {
        files.push("official-sources.toml".to_string());
    }
    let body: String = files
        .iter()
        .map(|f| {
            format!(
                "    ({f:?}, include_bytes!({:?})),\n",
                root.join(f).display().to_string()
            )
        })
        .collect();
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("catalog_files.rs");
    fs::write(
        out,
        format!("pub static FILES: &[(&str, &[u8])] = &[\n{body}];\n"),
    )
    .unwrap();
}
