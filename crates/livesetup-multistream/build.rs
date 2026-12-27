//! Fiche du programme (clic droit → Propriétés → Détails), exigée par les services de signature.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    tauri_winres::WindowsResource::new()
        .set("ProductName", "LiveSetup")
        .set("CompanyName", "Lorzkr")
        .set("FileDescription", "LiveSetup (relais multistream)")
        .set("LegalCopyright", "© 2026 Lorzkr, licence MIT")
        .compile_for(&["livesetup-relay"])
        .expect("fiche du programme");
}
