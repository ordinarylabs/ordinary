mod ops;

use axum::http::Request;
use cbwaw::Auth;
use skyhook::App;
use stewball::Storage;
use stewball::saferlmdb::Environment;
use tokio::net::TcpListener;

use axum::Router;
use axum::http::{HeaderName, HeaderValue, header};
use axum::response::Html;
use axum::routing::{get, put};

use axum::http::StatusCode;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;

use tower::ServiceBuilder;
use tower_http::compression::CompressionLayer;
use tower_http::decompression::RequestDecompressionLayer;
use tower_http::trace::{DefaultOnFailure, DefaultOnRequest, DefaultOnResponse, TraceLayer};
use tracing::Level;

const INDEX_HTML: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/public/index.html"));
const CLIENT_JS: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/public/pkg/client.js"));
const CLIENT_BG_WASM: &'static [u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/public/pkg/client_bg.wasm"
));
const PUBLIC_ASSETS_LOGO_PNG: &'static [u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/public/assets/logo.png"
));

const REQUEST_ID_HEADER: &'static str = "request-id";

pub struct ServerState {
    pub auth: Arc<Auth>,
    pub apps: Arc<Mutex<BTreeMap<String, (u16, Arc<App>, tokio::sync::broadcast::Sender<()>)>>>,
    pub dbs: Arc<Mutex<BTreeMap<String, (Arc<Environment>, Arc<Auth>, Arc<Storage>)>>>,
}

pub async fn server(
    state: Arc<ServerState>,
    port: String,
) -> Result<(), Box<dyn std::error::Error>> {
    let request_id = HeaderName::from_static(REQUEST_ID_HEADER);

    let service = Router::new()
        // console
        .route("/", get(|| async { Html(INDEX_HTML) }))
        .route(
            "/pkg/client.js",
            get(|| async {
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static(mime::TEXT_JAVASCRIPT.as_ref()),
                    )],
                    CLIENT_JS,
                )
            }),
        )
        .route(
            "/pkg/client_bg.wasm",
            get(|| async {
                (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "application/wasm")],
                    CLIENT_BG_WASM,
                )
            }),
        )
        .route(
            "/assets/logo.png",
            get(|| async {
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static(mime::IMAGE_PNG.as_ref()),
                    )],
                    PUBLIC_ASSETS_LOGO_PNG,
                )
            }),
        )
        // auth ops
        .route("/login_start", put(ops::auth::login_start))
        .route("/login_finish", put(ops::auth::login_finish))
        .route("/logout", put(ops::auth::logout))
        .route("/access_get", put(ops::auth::access_get))
        // user ops
        .route("/user_list", put(ops::user::list))
        .route("/user_create", put(ops::user::create))
        .route("/user_add", put(ops::user::add))
        .route("/user_assign", put(ops::user::assign))
        .route("/user_remove", put(ops::user::remove))
        .route("/user_settings_get", put(ops::user::get_settings))
        .route("/user_settings_put", put(ops::user::put_settings))
        // env config ops
        .route("/config_get", put(ops::config::get))
        .route("/config_put", put(ops::config::put))
        // app ops
        .route("/app_deploy", put(ops::app::deploy))
        .route("/app_patch", put(ops::app::patch))
        .route("/app_migrate", put(ops::app::migrate))
        .route("/app_list", put(ops::app::list))
        .route("/app_bridge", put(ops::app::bridge))
        .route("/app_kill/{domain}", put(ops::app::kill))
        .route("/app_erase/{domain}", put(ops::app::erase))
        // assets ops
        .route("/assets_write/{domain}/{*path}", put(ops::assets::write))
        // template ops
        .route(
            "/template_upload/{domain}/{*path}",
            put(ops::template::upload),
        )
        // action ops
        .route(
            "/action_install/{domain}/{*path}",
            put(ops::action::install),
        )
        // content ops
        .route("/content_update/{domain}", put(ops::content::update))
        .fallback(|| async { (StatusCode::NOT_FOUND, "404 not found") })
        .with_state(state)
        .layer(
            ServiceBuilder::new()
                .layer(RequestDecompressionLayer::new())
                .layer(CompressionLayer::new()),
        )
        .layer(
            ServiceBuilder::new()
                .layer(SetRequestIdLayer::new(request_id.clone(), MakeRequestUuid))
                .layer(
                    TraceLayer::new_for_http()
                        .make_span_with(|req: &Request<_>| {
                            tracing::info_span!(
                                "req",
                                method = %req.method(),
                                uri = %req.uri(),
                                version = ?req.version(),
                                headers = ?req.headers(),
                            )
                        })
                        .on_request(DefaultOnRequest::new().level(Level::DEBUG))
                        .on_response(
                            DefaultOnResponse::new()
                                .level(Level::INFO)
                                .latency_unit(tower_http::LatencyUnit::Micros),
                        )
                        .on_failure(
                            DefaultOnFailure::new()
                                .level(Level::ERROR)
                                .latency_unit(tower_http::LatencyUnit::Micros),
                        ),
                )
                .layer(PropagateRequestIdLayer::new(request_id)),
        );

    tracing::debug!("listening on http://0.0.0.0:{port}");
    let listener = TcpListener::bind(format!("0.0.0.0:{port}")).await.unwrap();
    axum::serve(listener, service).await?;

    Ok(())
}
