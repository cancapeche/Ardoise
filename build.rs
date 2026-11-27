// Intègre l'icône et les informations de version dans l'exécutable Windows.
fn main() {
    println!("cargo:rerun-if-changed=assets/ardoise.rc");
    println!("cargo:rerun-if-changed=assets/ardoise.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/ardoise.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
