fn main() {
    // Exe simgesi. windres, gnu araç zincirinin parçasıdır.
    println!("cargo:rerun-if-changed=simge/simge.rc");
    println!("cargo:rerun-if-changed=simge/simge.ico");
    let cikti = format!("{}/simge.o", std::env::var("OUT_DIR").unwrap());
    let durum = std::process::Command::new("windres").args(["simge/simge.rc", "-O", "coff", "-o", &cikti]).status();
    assert!(durum.expect("windres bulunamadı").success(), "windres simgeyi derleyemedi");
    println!("cargo:rustc-link-arg-bins={cikti}");
    println!("cargo:rerun-if-changed=ceviri");
    let ayar = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into())
        .with_bundled_translations("ceviri").with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/sohbet.slint", ayar).unwrap();
}
