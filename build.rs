//! Embeds trtx.manifest in the exe.
fn main() {
    println!("cargo:rerun-if-changed=trtx.manifest");
    let var = |k| std::env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") == "windows" && var("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}\\trtx.manifest", var("CARGO_MANIFEST_DIR"));
    }
}
