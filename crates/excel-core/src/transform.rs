use anyhow::{Result, anyhow, bail};
use oxc::{
    allocator::Allocator,
    codegen::Codegen,
    parser::Parser,
    semantic::SemanticBuilder,
    span::SourceType,
    transformer::{TransformOptions, Transformer},
};
use std::path::Path;

/// Only user modules receive JSX source locations. Inside the component
/// library those would replace the locations of the user's declarations.
pub fn transform(path: &Path, source: &str, user: bool) -> Result<String> {
    if path.extension().is_some_and(|ext| ext == "json") {
        let value: serde_json::Value = serde_json::from_str(source)?;
        return Ok(format!(
            "export default JSON.parse({});",
            serde_json::to_string(&value.to_string())?
        ));
    }
    let allocator = Allocator::default();
    let ty = SourceType::from_path(path).map_err(|e| anyhow!("{e}"))?;
    let parsed = Parser::new(&allocator, source, ty).parse();
    if let Some(d) = parsed.diagnostics.into_iter().next() {
        bail!("{}", d.render_with_source_code(source.to_owned()));
    }
    let mut program = parsed.program;
    let checked = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .with_enum_eval(true)
        .build(&program);
    if let Some(d) = checked.diagnostics.into_iter().next() {
        bail!("{}", d.render_with_source_code(source.to_owned()));
    }
    let mut options = TransformOptions::default();
    options.jsx.import_source = Some("@excel-draw/core".to_owned());
    options.jsx.development = user;
    options.jsx.conform();
    let transformed = Transformer::new(&allocator, path, &options)
        .build_with_scoping(checked.semantic.into_scoping(), &mut program);
    if let Some(d) = transformed.diagnostics.into_iter().next() {
        bail!("{}", d.render_with_source_code(source.to_owned()));
    }
    Ok(Codegen::new().build(&program).code)
}
