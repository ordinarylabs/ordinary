/// generated code
use askama::Template;
use wasm_bindgen::prelude::*;

struct User {
    name: String,
}

#[derive(Template)]
#[template(path = "index.html")]
struct IndexHtmlTemplate {
    user: User,
}

#[wasm_bindgen]
pub fn render_index_html(name: String) -> String {
    IndexHtmlTemplate {
        user: User { name },
    }
    .render()
    .unwrap()
}
