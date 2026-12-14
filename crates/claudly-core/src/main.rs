use claudly_core::{default_projects_dir, find_jsonl, summarize_files, to_json};
use std::path::PathBuf;

fn main() {
    let dir = std::env::args().nth(1).map(PathBuf::from).or_else(default_projects_dir);
    let Some(dir) = dir else {
        eprintln!("No encuentro la carpeta de usuario.");
        std::process::exit(1);
    };
    let files = find_jsonl(&dir);
    eprintln!("{} archivos JSONL en {}", files.len(), dir.display());
    println!("{}", to_json(&summarize_files(&files)));
}
