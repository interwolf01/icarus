fn main() {
    // Exe simgesi. windres, gnu araç zincirinin parçasıdır.
    println!("cargo:rerun-if-changed=simge/simge.rc");
    println!("cargo:rerun-if-changed=simge/simge.ico");
    let cikti = format!("{}/simge.o", std::env::var("OUT_DIR").unwrap());
    let durum = std::process::Command::new("windres").args(["simge/simge.rc", "-O", "coff", "-o", &cikti]).status();
    assert!(durum.expect("windres bulunamadı").success(), "windres simgeyi derleyemedi");
    println!("cargo:rustc-link-arg-bins={cikti}");
    slint_build::compile_with_config("ui/sohbet.slint", slint_build::CompilerConfiguration::new().with_style("fluent-dark".into())).unwrap();
}
