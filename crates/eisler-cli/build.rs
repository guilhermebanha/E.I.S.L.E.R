//! Build script for `eisler-cli`.
//! Ensures Cargo automatically re-embeds `web/dist` whenever the compiled
//! Svelte/Vite frontend bundle changes on disk.

fn main() {
    println!("cargo:rerun-if-changed=../../web/dist");
    println!("cargo:rerun-if-changed=../../web/dist/index.html");
}
