//! Build script: embeds the multi-resolution Windows `.ico` resource into `guides.exe`.

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/guides.ico");

    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_TARGET_OS").as_deref() == Some(std::ffi::OsStr::new("windows")) {
        let manifest_dir = std::path::PathBuf::from(
            std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"),
        );
        let icon_path = manifest_dir
            .join("assets")
            .join("icons")
            .join("guides.ico");
        let rc_path =
            std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR not set"))
                .join("guides.rc");

        let escaped = icon_path.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(&rc_path, format!("1 ICON \"{escaped}\"\n"))
            .expect("failed to write Windows resource script");

        embed_resource::compile(&rc_path, embed_resource::NONE);
    }
}
