fn main() {
    slint_build::compile_with_config(
        "ui/app.slint",
        slint_build::CompilerConfiguration::new()
            .with_style("fluent".into())
            .with_bundled_translations("translations")
            .with_default_translation_context(slint_build::DefaultTranslationContext::None),
    )
    .expect("compilation de l'interface Slint");
    #[cfg(windows)]
    {
        if std::path::Path::new("assets/taskflow.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/taskflow.ico");
            res.set("FileDescription", "iWillDoIt");
            res.set("ProductName", "iWillDoIt");
            let _ = res.compile();
        }
    }
}
