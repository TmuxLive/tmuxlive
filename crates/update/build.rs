fn main() {
    // Build target, used to pick the right package from the release.
    println!("cargo:rustc-env=TMUXLIVE_TARGET={}", std::env::var("TARGET").unwrap());
    println!("cargo:rerun-if-changed=../../keys/release-signing.pub");
}
