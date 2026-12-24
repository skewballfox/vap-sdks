use coap_calls_build::{Builder, Containers};
use std::path::{Path, PathBuf};

fn main() {
    let proto = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("proto");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut files = Vec::new();
    find(&proto.join("vap"), &mut files);
    files.sort();
    println!("cargo:rerun-if-changed={}", proto.join("vap").display());
    for (feature, containers, name) in
        [("FIXED", Containers::Heapless, "fixed.rs"), ("HEAP", Containers::Alloc, "heap.rs")]
    {
        if std::env::var_os(format!("CARGO_FEATURE_{feature}")).is_some()
            && let Err(e) = Builder::new(containers).include(&proto).compile(&files, out.join(name))
        {
            panic!("the contract cannot be compiled:\n{e}");
        }
    }
}

fn find(dir: &Path, files: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).expect("the contract is in `proto`") {
        let p = e.unwrap().path();
        if p.is_dir() {
            find(&p, files);
        } else if p.extension().is_some_and(|x| x == "proto") {
            files.push(p);
        }
    }
}
