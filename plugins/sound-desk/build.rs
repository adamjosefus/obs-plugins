use std::path::Path;

fn main() {
    // libobs symbols come from the running OBS process.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-undefined,dynamic_lookup");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=panel/dist/index.html");
    if !Path::new("panel/dist/index.html").exists() {
        panic!("The panel is not built. Run: cd plugins/sound-desk/panel && bun install && bun run build");
    }
}
