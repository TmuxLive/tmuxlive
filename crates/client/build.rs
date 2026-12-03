//! Recompila quando um catálogo de tradução muda: a macro do Fluent embute os
//! `.ftl` no binário, mas não avisa o Cargo sobre eles.

fn main() {
    println!("cargo:rerun-if-changed=locales");
    for dir in std::fs::read_dir("locales").into_iter().flatten().flatten() {
        println!("cargo:rerun-if-changed={}", dir.path().display());
        for f in std::fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            println!("cargo:rerun-if-changed={}", f.path().display());
        }
    }
}
