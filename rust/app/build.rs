fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config("ui/app.slint", config).expect("interface");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "windows") {
        println!("cargo:rerun-if-changed=ui/icons/astra.ico");
        winresource::WindowsResource::new().set_icon("ui/icons/astra.ico").set("ProductName", "Astra light").compile().expect("icon");
    }
}
