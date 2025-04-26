use askama::Template;
use wasm_bindgen::prelude::*;

#[derive(Template)]
#[template(path = "index.html")]
struct IndexHtmlTemplate {
    // fields should all be generated
}

#[wasm_bindgen]
pub fn render_index_html() -> String {
    IndexHtmlTemplate {}.render().unwrap()
}

#[wasm_bindgen]
pub fn extension_req(name: String, json: String) -> Vec<u8> {
    // deserialize JSON
    // validate against config
    vec![]
}

#[wasm_bindgen]
pub fn integration_req(name: String, json: String) -> Vec<u8> {
    vec![]
}

enum TemplateKind {
    Page,
    Fragment,
}

enum ExtensionArg {}

enum TemplateVariable {
    Model {
        name: String,
        properties: Vec<String>,
    },
    Integration {
        name: String,
        send: Vec<String>,
        recv: Vec<String>,
    },
    Extension {
        name: String,
        accepts: Vec<ExtensionArg>,
        returns: Vec<String>,
    },
}

enum TemplateAction {
    Integration {
        name: String,
        send: Vec<String>,
        recv: Vec<String>,
    },
    Extension {
        name: String,
        accepts: Vec<ExtensionArg>,
        returns: Vec<String>,
    },
}

struct TemplateConfig {
    kind: TemplateKind,
    cache: String,
    path: String,
    variables: Vec<TemplateVariable>,
    actions: Vec<TemplateAction>,
}

// this file needs to include:
// - full client code for all server interaction
// - every template and their respective configurations (which models, integrations and extensions they will interact with)
