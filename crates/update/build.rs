fn main() {
    // Alvo da compilação, usado para escolher o pacote certo na release.
    println!("cargo:rustc-env=TMUXLIVE_TARGET={}", std::env::var("TARGET").unwrap());
    println!("cargo:rerun-if-changed=../../keys/release-signing.pub");
}
