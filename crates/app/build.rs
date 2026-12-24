//! Lists the pictures of the Help screen, so that a new one is part of the program without a line of code.
use std::{env, fs, path::Path};

fn main() {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../ui/help");
    println!("cargo:rerun-if-changed={}", folder.display());
    let mut names: Vec<String> = fs::read_dir(&folder).into_iter().flatten().filter_map(|f| f.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with(".webp")).collect();
    names.sort();
    let rows: String = names.iter().map(|n| format!("({:?}, include_bytes!({:?})),\n", format!("help/{n}"), folder.join(n).display().to_string())).collect();
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("help.rs"), format!("pub static HELP: &[(&str, &[u8])] = &[\n{rows}];\n")).unwrap();
}
