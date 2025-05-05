use startmeup::ExtensionConfig;

const BUILTIN_JS: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/static/builtin.js"));

pub fn generate_extension_callers(configs: Vec<ExtensionConfig>) -> String {
    // append to the base of the end of the /wasm/client.js file
    let mut js = BUILTIN_JS.to_string();

    return js;
}
