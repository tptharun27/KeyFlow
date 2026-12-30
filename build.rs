fn main() {
    println!("cargo:rerun-if-changed=assets/keyflow-v3.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("icon.o");
    let status = std::process::Command::new("windres")
        .args(["-i", "assets/app.rc", "-O", "coff", "-o"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    println!("cargo:rustc-link-arg={}", out.display());
}
