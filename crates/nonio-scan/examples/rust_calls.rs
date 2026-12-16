//! D38 harness for Rust: every call expression of a repo's Rust files, one per line, as
//! `file<TAB>line<TAB>column<TAB>symbol id` (0-based line and column of the called name, in UTF-16 units as
//! language servers count; the id is `-` when the scanner gives no call). `cargo run --release -p nonio-scan
//! --example rust_calls -- <repo>`. A second file argument gets every symbol: `id<TAB>start line<TAB>end line<TAB>kind`.

use std::fs;
use std::path::Path;
use std::rc::Rc;

use nonio_scan::{graph_facts, rust_call_sites};

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(name.as_str(), ".git" | "node_modules" | "target" | "vendor") {
                walk(root, &p, out);
            }
        } else {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if rel.ends_with(".rs") || rel == "Cargo.toml" || rel.ends_with("/Cargo.toml") {
                out.push(rel);
            }
        }
    }
}

fn position(text: &str, byte: usize) -> (usize, usize) {
    let before = &text[..byte];
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].encode_utf16().count())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let mut files = Vec::new();
    walk(root, root, &mut files);
    files.sort();
    let texts: Vec<(String, Rc<str>)> =
        files.iter().filter_map(|f| Some((f.clone(), Rc::from(fs::read_to_string(root.join(f)).ok()?)))).collect();
    let start = std::time::Instant::now();
    let sites = rust_call_sites(&texts);
    let took = start.elapsed();
    let text_of: std::collections::HashMap<&str, &str> = texts.iter().map(|(p, t)| (p.as_str(), &**t)).collect();
    let mut resolved = 0;
    for (file, byte, id) in &sites {
        let (line, col) = position(text_of[file.as_str()], *byte);
        resolved += usize::from(id.is_some());
        println!("{file}\t{line}\t{col}\t{}", id.as_deref().unwrap_or("-"));
    }
    if let Some(out) = args.get(2) {
        let mut lines = String::new();
        for (path, facts) in graph_facts(&texts) {
            let Some(text) = text_of.get(path.as_str()) else { continue };
            for s in &facts.symbols {
                let (a, _) = position(text, s.span.start);
                let (b, _) = position(text, s.span.end);
                lines.push_str(&format!("{}\t{a}\t{b}\t{:?}\n", s.id, s.kind));
            }
        }
        fs::write(out, lines).unwrap();
    }
    eprintln!("files {} | call expressions {} | resolved {resolved} | {took:?}", texts.len(), sites.len());
}
