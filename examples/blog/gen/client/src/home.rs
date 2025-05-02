/// generated code
use askama::Template;
use wasm_bindgen::prelude::*;

#[derive(Template)]
#[template(path = "home.html")]
struct HomeHtmlTemplate {}

#[wasm_bindgen]
pub fn render_index_html() -> String {
    HomeHtmlTemplate {}.render().unwrap()
}
