use configinator::ActionConfig;

const BUILTIN_JS: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/static/builtin.js"));

pub fn generate_action_callers(configs: Vec<ActionConfig>) -> String {
    let mut js = BUILTIN_JS.to_string();

    // todo: generate all the forms/functions

    return js;
}
