//! Embed the Windows version resource, the same one `svelpix-desktop.exe` carries.

include!("../windows_version_info.rs");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    {
        let rc = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"))
            .join("version.rc");
        std::fs::write(&rc, version_info()?)?;
        embed_resource::compile(rc, embed_resource::NONE).manifest_required()?;
    }
    Ok(())
}
