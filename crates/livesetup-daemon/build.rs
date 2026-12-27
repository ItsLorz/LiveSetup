//! Manifeste Windows embarqué : Common Controls v6.
//!
//! `muda` (menu de la zone de notification) importe `TaskDialogIndirect`, qui n'existe que dans
//! comctl32 v6. Sans manifeste, Windows charge comctl32 v5 et refuse de lancer l'exécutable
//! (STATUS_ENTRYPOINT_NOT_FOUND, 0xC0000139).
//!
//! Et la fiche du programme (nom, version, éditeur), exigée par les services de signature.
fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows") && target.contains("msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
    println!("cargo:rerun-if-changed=build.rs");
    if target.contains("windows") {
        tauri_winres::WindowsResource::new()
            .set("ProductName", "LiveSetup")
            .set("CompanyName", "Lorzkr")
            .set("FileDescription", "LiveSetup (près de l'horloge)")
            .set("LegalCopyright", "© 2026 Lorzkr, licence MIT")
            .compile_for(&["livesetup-daemon"])
            .expect("fiche du programme");
    }
}
