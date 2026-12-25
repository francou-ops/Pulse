fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config("ui/pulse.slint", config)
        .expect("No se pudo compilar la interfaz Slint");
}
