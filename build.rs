fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=proto");
    println!("cargo:rerun-if-changed=assets/icona.ico");
    // Genera i tipi Rust dallo schema ufficiale della telemetria (cartella proto/).
    // protox è un compilatore protobuf in Rust: non serve installare protoc.
    let schema = protox::compile(["sc/game/telemetry/v1/api.proto"], ["proto"])?;
    tonic_prost_build::configure().compile_fds(schema)?;

    // Icona e scheda "Dettagli" dell'exe. La versione la prende da Cargo.toml.
    if std::env::var("CARGO_CFG_TARGET_OS")? == "windows" {
        winresource::WindowsResource::new()
            .set_icon("assets/icona.ico")
            .set("ProductName", "Luci VIRPIL")
            .set("FileDescription", "Luci VIRPIL")
            .set("CompanyName", "MrRevo")
            .set("LegalCopyright", "MrRevo")
            .compile()?;
    }
    Ok(())
}
