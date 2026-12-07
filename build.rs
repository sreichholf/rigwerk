// rust-i18n reads `locales/` through its macro, which Cargo does not track.
// Without this, a translation edit needs a touched source file to rebuild.
fn main() {
    println!("cargo:rerun-if-changed=locales");
}
