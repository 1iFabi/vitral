// Puts dist/, Vitral Glass and the licences inside the exe.
use std::{fmt::Write, fs, path::Path};
fn walk(dir: &Path, base: &Path, out: &mut String) {
    let mut list: Vec<_> = fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e} (run node build.mjs first)", dir.display())).map(|e| e.unwrap().path()).collect();
    list.sort();
    for p in list {
        if p.is_dir() { walk(&p, base, out); continue }
        writeln!(out, "({:?}, include_bytes!({:?})),", p.strip_prefix(base).unwrap().to_str().unwrap().replace('\\', "/"), p.to_str().unwrap()).unwrap();
    }
}
fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let mut s = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
    for kind in ["themes", "widgets", "plugins"] { walk(&root.join("dist").join(kind), &root.join("dist"), &mut s); }
    writeln!(s, "];\npub const GLASS: &[u8] = include_bytes!({:?});\npub const NOTICES: &[u8] = include_bytes!({:?});",
        root.join("glass/target-pub/release/vitral-glass.exe").to_str().unwrap(), root.join("THIRD-PARTY.md").to_str().unwrap()).unwrap();
    fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("files.rs"), s).unwrap();
    for f in ["dist", "glass/target-pub/release/vitral-glass.exe", "THIRD-PARTY.md"] { println!("cargo:rerun-if-changed={}", root.join(f).display()); }
    // the dialog with named buttons needs version 6 of the Windows controls
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
}
