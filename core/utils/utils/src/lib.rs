pub mod middleware;
mod server;

pub use server::*;
use time::format_description;
use time::format_description::BorrowedFormatItem;

use serde::Deserialize;
use tokio::signal;
use valuable::Valuable;

pub static GMT_FORMAT: std::sync::LazyLock<Vec<BorrowedFormatItem<'static>>> =
    std::sync::LazyLock::new(|| {
        format_description::parse(
            "[weekday repr:short], [day] [month repr:short] [year] [hour]:[minute]:[second] GMT",
        )
        .expect("failed to create format")
    });

#[cfg_attr(tracing_unstable, derive(Valuable))]
#[derive(Deserialize)]
pub struct CspReport {
    pub age: i64,
    pub body: CspReportBody,
    pub r#type: String,
    pub url: String,
    pub user_agent: String,
}

#[cfg_attr(tracing_unstable, derive(Valuable))]
#[derive(Deserialize)]
pub struct CspReportBody {
    pub blocked_url: String,
    pub column_number: i64,
    pub disposition: String,
    pub document_url: String,
    pub effective_directive: String,
    pub line_number: i64,
    pub original_policy: String,
    pub referrer: String,
    pub sample: String,
    pub source_file: String,
    pub status_code: i64,
}

pub async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
