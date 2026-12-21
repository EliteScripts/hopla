//! Embeds the catalog (recipes, sources allowlist, reference projects, evidence, index) in the
//! binary, so an installed `hopla` works anywhere without a checkout. Fixtures are not embedded.
//! index.json is left out: nothing reads it at run time.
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
    // `catalog` in the crate: a link to the workspace's catalog/, a real directory in the published
    // package. Without link support (some Windows checkouts), the workspace's catalog/ itself.
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).to_path_buf();
    let root = [dir.join("catalog"), dir.join("../../catalog")]
        .into_iter()
        .find(|p| p.join("recipes").is_dir())
        .expect("catalog/ in the crate or next to the workspace");
    let root = root.canonicalize().expect("catalog/ readable");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    for sub in ["recipes", "evidence", "benchmarks"] {
        walk(&root, &root.join(sub), &mut files);
        println!("cargo:rerun-if-changed={}", root.join(sub).display());
    }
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
