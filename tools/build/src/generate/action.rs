use configinator::ActionConfig;

const APPEND_WASM_JS: &'static str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/append_wasm.js"
));

pub fn generate_action_callers(configs: Vec<ActionConfig>) -> String {
    let mut js = APPEND_WASM_JS.to_string();

    // todo: generate all the forms/functions

    return js;
}
