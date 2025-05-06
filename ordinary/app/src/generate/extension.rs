use startmeup::ExtensionConfig;

const BUILTIN_JS: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/static/builtin.js"));

pub fn generate_extension_callers(configs: Vec<ExtensionConfig>) -> String {
    let mut js = BUILTIN_JS.to_string();

    // todo: generate all the forms/functions

    return js;
}
