fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Version 0.0.0 (majeur.mineur.correctif) : le dernier chiffre avance à chaque commit.
        let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
        let mut parts = ver.split('.');
        let major: u64 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let minor: u64 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let patch: u64 = parts
            .next()
            .and_then(|p| p.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|p| p.parse().ok())
            .unwrap_or(0);
        let v = (major << 48) | (minor << 32) | (patch << 16);

        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/rustdock.ico");
        res.set("ProductName", "RustDock");
        res.set("FileDescription", "RustDock - dock Windows natif en Rust");
        res.set("CompanyName", "France-OPG");
        res.set("LegalCopyright", "MIT - France-OPG (fopg.fr / rustdock.fopg.fr)");
        res.set_version_info(winres::VersionInfo::FILEVERSION, v);
        res.set_version_info(winres::VersionInfo::PRODUCTVERSION, v);
        let _ = res.compile();
    }
    println!("cargo:rerun-if-changed=assets/rustdock.ico");
    println!("cargo:rerun-if-changed=assets/conf-default.rudo");
    println!("cargo:rerun-if-changed=build.rs");
}
