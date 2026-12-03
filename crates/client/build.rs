//! Rebuilds when a translation catalog changes: the Fluent macro embeds the
//! `.ftl` files in the binary but does not tell Cargo about them.

fn main() {
    println!("cargo:rerun-if-changed=locales");
    for dir in std::fs::read_dir("locales").into_iter().flatten().flatten() {
        println!("cargo:rerun-if-changed={}", dir.path().display());
        for f in std::fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            println!("cargo:rerun-if-changed={}", f.path().display());
        }
    }
}
