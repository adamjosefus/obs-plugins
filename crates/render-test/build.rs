//! Links the real libobs. On macOS and Windows it comes from an installed OBS.
fn main() {
    println!("cargo:rerun-if-env-changed=OBS_FRAMEWORKS");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => {
            println!("cargo:rustc-link-lib=obs");
            println!("cargo:rustc-link-lib=X11");
        }
        Ok("macos") => {
            let dir = std::env::var("OBS_FRAMEWORKS")
                .unwrap_or_else(|_| "/Applications/OBS.app/Contents/Frameworks".into());
            println!("cargo:rustc-link-arg={dir}/libobs.framework/Versions/A/libobs");
            println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
        }
        _ => {}
    }
}
