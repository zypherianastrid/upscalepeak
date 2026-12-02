use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        let manifest_dir = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
        );
        let icon_dir = manifest_dir.join("..").join("..").join("assets").join("icons");
        let icon_path = icon_dir.join("upscalepeak.ico");
        let rc_path = manifest_dir.join("resources").join("installer.rc");

        println!("cargo:rerun-if-changed={}", rc_path.display());
        println!("cargo:rerun-if-changed={}", icon_path.display());

        embed_resource::compile(&rc_path, embed_resource::ParamsIncludeDirs([icon_dir]))
            .manifest_required()
            .expect("failed to compile Windows resource script installer.rc");
    }
}
