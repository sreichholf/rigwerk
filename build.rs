// rust-i18n reads `locales/` through its macro, which Cargo does not track.
// Without this, a translation edit needs a touched source file to rebuild.
fn main() {
    println!("cargo:rerun-if-changed=locales");
    // `cfg(windows)` here is the host, which is the one that carries `rc`.
    #[cfg(windows)]
    embed_windows_icon();
}

/// Explorer, a shortcut and a taskbar pin take the file icon from the PE
/// resource, which the window icon `main` sets at run time never reaches.
/// `rc` ships with the MSVC toolchain, so the GNU target goes without.
#[cfg(windows)]
fn embed_windows_icon() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon("assets/rigwerk.ico")
        .set("FileDescription", "RigWerk")
        .set("ProductName", "RigWerk")
        .compile()
        .expect("the Windows icon resource compiles");
}
