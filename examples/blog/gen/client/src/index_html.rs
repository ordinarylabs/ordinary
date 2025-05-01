/// generated code
use askama::Template;
use wasm_bindgen::prelude::*;

#[derive(Template)]
#[template(path = "index.html")]
struct IndexHtmlTemplate {}

#[wasm_bindgen]
pub fn render_index_html(name: String) -> String {
    IndexHtmlTemplate {}.render().unwrap()
}
