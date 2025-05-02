/// generated code
use askama::Template;
use wasm_bindgen::prelude::*;

#[derive(Template)]
#[template(path = "home.html")]
struct HomeTemplate {}

#[wasm_bindgen]
pub fn render_home() -> String {
    HomeTemplate {}.render().unwrap()
}
