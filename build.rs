// Faz o .exe pedir administrador (a tela "Sim ou Não" do Windows) ao abrir.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let alvo = |v: &str| std::env::var(v).unwrap_or_default();
    if alvo("CARGO_CFG_TARGET_OS") == "windows" && alvo("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='requireAdministrator' uiAccess='false'");
    }
}
