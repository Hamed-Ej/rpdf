//! Embed the Windows application icon into the executable.
//!
//! GPUI's Windows backend loads the window-class icon from resource ID 1 of
//! the running executable, which also gives Explorer, the taskbar and Alt-Tab
//! the same icon.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/icon.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("failed to embed the Windows application icon");
    }
}
