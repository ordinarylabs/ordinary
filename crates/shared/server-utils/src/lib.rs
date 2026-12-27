#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![expect(clippy::missing_errors_doc, clippy::cast_precision_loss)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod compression;
pub mod dns;
pub mod events;
pub mod headers;
pub mod json;
pub mod metrics;
pub mod middleware;
pub mod reports;
pub mod response;
mod server;
pub mod tcp;
pub mod tls;

use ordinary_config::COMMIT_HASH;

use axum::http::StatusCode;
use axum::http::header::{InvalidHeaderName, InvalidHeaderValue};
use axum::response::{IntoResponse, Response};
pub use server::*;
use std::sync::LazyLock;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use tokio::signal;

#[cfg(tracing_unstable)]
use crate::json::JsonValuable;
use ordinary_auth::OrdinaryAuthServerError;
#[cfg(tracing_unstable)]
use valuable::{Mappable, Valuable, Value, Visit};

#[derive(thiserror::Error, Debug)]
pub enum Fail {
    #[error("{0}")]
    Forbidden(&'static str),
    #[error("{0}")]
    NotFound(&'static str),
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    ExpectationFailed(String),
    #[error("{0}")]
    Unauthorized(&'static str),
    #[error("{0}")]
    MethodNotAllowed(String),
    #[error("{0}")]
    UnsupportedMediaType(&'static str),
    #[error("{0} '{1}' already exists")]
    Conflict(
        /// item
        &'static str,
        /// name
        String,
    ),
    #[error("{0}")]
    PayloadTooLarge(&'static str),
    #[error("{0}")]
    NotImplemented(&'static str),
    #[error("{0}")]
    InternalServerError(&'static str),
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
    #[error(transparent)]
    FlexBufferError(#[from] flexbuffers::ReaderError),
    #[error(transparent)]
    AuthError(#[from] OrdinaryAuthServerError),
    #[error(transparent)]
    DeserializeError(#[from] serde::de::value::Error),
    #[error(transparent)]
    TimeErrorFormat(#[from] time::error::Format),
    #[error(transparent)]
    SimdJsonError(#[from] simd_json::Error),
    #[error(transparent)]
    InvalidHeaderName(#[from] InvalidHeaderName),
    #[error(transparent)]
    InvalidHeaderValue(#[from] InvalidHeaderValue),
}

impl IntoResponse for Fail {
    #[expect(clippy::too_many_lines)]
    fn into_response(self) -> Response {
        match self {
            Self::Forbidden(msg) => {
                tracing::warn!("{msg}");
                (StatusCode::FORBIDDEN, msg).into_response()
            }
            Self::NotFound(msg) => {
                tracing::warn!("{msg}");
                (StatusCode::NOT_FOUND, msg).into_response()
            }
            Self::BadRequest(msg) => {
                tracing::warn!("{msg}");
                (StatusCode::BAD_REQUEST, msg).into_response()
            }
            Self::PayloadTooLarge(msg) => {
                tracing::warn!("{msg}");
                (StatusCode::PAYLOAD_TOO_LARGE, msg).into_response()
            }
            Self::DeserializeError(err) => {
                let err_str = err.to_string();
                tracing::warn!("{err_str}");
                (StatusCode::BAD_REQUEST, err_str).into_response()
            }
            Self::Unauthorized(msg) => {
                tracing::warn!("{msg}");
                (StatusCode::UNAUTHORIZED, msg).into_response()
            }
            Self::MethodNotAllowed(msg) => {
                tracing::warn!("{msg}");
                (StatusCode::METHOD_NOT_ALLOWED, msg).into_response()
            }
            Self::UnsupportedMediaType(msg) => {
                tracing::warn!("{msg}");
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, msg).into_response()
            }
            Self::ExpectationFailed(msg) => {
                tracing::warn!("{msg}");
                (StatusCode::EXPECTATION_FAILED, msg).into_response()
            }
            Self::Conflict(..) => {
                tracing::warn!("{}", self.to_string());
                (StatusCode::CONFLICT, self.to_string()).into_response()
            }
            Self::NotImplemented(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                (StatusCode::NOT_IMPLEMENTED, err).into_response()
            }
            Self::InternalServerError(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                (StatusCode::INTERNAL_SERVER_ERROR, err).into_response()
            }
            Self::Anyhow(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response()
            }
            Self::FlexBufferError(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response()
            }
            Self::TimeErrorFormat(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response()
            }
            Self::SimdJsonError(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response()
            }
            Self::InvalidHeaderName(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response()
            }
            Self::InvalidHeaderValue(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response()
            }
            Self::AuthError(err) => {
                match err {
                    // todo: audit which if any of these leaks useful information
                    // todo: to a credential-stuffing entity
                    OrdinaryAuthServerError::AccountAlreadyExists(..) => {
                        tracing::warn!("{err}");
                        (StatusCode::CONFLICT, err.to_string()).into_response()
                    }
                    OrdinaryAuthServerError::AccountNotFound(..) => {
                        tracing::warn!("{err}");
                        (StatusCode::NOT_FOUND, err.to_string()).into_response()
                    }
                    OrdinaryAuthServerError::AccountDeleted(..) => {
                        tracing::warn!("{err}");
                        (StatusCode::GONE, err.to_string()).into_response()
                    }
                    OrdinaryAuthServerError::Unauthorized(..) => {
                        tracing::warn!("{err}");
                        (StatusCode::UNAUTHORIZED, err.to_string()).into_response()
                    }
                    OrdinaryAuthServerError::MfaCodesDoNotMatch => {
                        tracing::warn!("{err}");
                        (StatusCode::UNAUTHORIZED, err.to_string()).into_response()
                    }
                    OrdinaryAuthServerError::InvalidRecoveryCode
                    | OrdinaryAuthServerError::NonContributorySharedSecret => {
                        tracing::warn!("{err}");
                        (StatusCode::UNAUTHORIZED, err.to_string()).into_response()
                    }
                    OrdinaryAuthServerError::Formatting(msg) => {
                        tracing::warn!("{msg}");
                        (StatusCode::BAD_REQUEST, msg).into_response()
                    }
                    OrdinaryAuthServerError::NotConfigured(..) => {
                        tracing::error!(%err, file = %file!(), line = %line!());
                        (StatusCode::NOT_IMPLEMENTED, err.to_string()).into_response()
                    }
                    _ => {
                        tracing::error!(%err, file = %file!(), line = %line!());
                        StatusCode::INTERNAL_SERVER_ERROR.into_response()
                    }
                }
            }
        }
    }
}

pub static ORDINARYD_SEMVER: LazyLock<String> =
    LazyLock::new(|| format!("{}+git.{COMMIT_HASH}", env!("CARGO_PKG_VERSION")));

#[cfg(target_os = "macos")]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"), " (macOS)");
#[cfg(target_os = "linux")]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"), " (Linux)");
#[cfg(target_os = "freebsd")]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"), " (FreeBSD)");
#[cfg(target_os = "netbsd")]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"), " (NetBSD)");
#[cfg(all(
    unix,
    not(target_os = "macos"),
    not(target_os = "linux"),
    not(target_os = "freebsd"),
    not(target_os = "netbsd")
))]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"), " (Unix)");
#[cfg(all(
    not(unix),
    not(target_os = "macos"),
    not(target_os = "linux"),
    not(target_os = "freebsd"),
    not(target_os = "netbsd")
))]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"));

pub static GMT_FORMAT: &[BorrowedFormatItem<'static>] = format_description!(
    "[weekday repr:short], [day] [month repr:short] [year] [hour]:[minute]:[second] GMT"
);

struct GuestFields(pub Vec<(String, String)>);

#[cfg(not(tracing_unstable))]
impl std::fmt::Display for GuestFields {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use std::fmt::Write;

        f.write_char('{')?;

        let len = self.0.len();
        let last_i = if len > 0 { len - 1 } else { 0 };

        for (i, (k, v)) in self.0.iter().enumerate() {
            write!(f, "\"{k}\":\"{v}\"")?;

            if i < last_i {
                f.write_char(',')?;
            }
        }

        f.write_char('}')
    }
}

#[cfg(tracing_unstable)]
impl Mappable for GuestFields {
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.0.len(), Some(self.0.len()))
    }
}

#[cfg(tracing_unstable)]
impl Valuable for GuestFields {
    fn as_value(&self) -> Value<'_> {
        Value::Mappable(self)
    }

    fn visit(&self, visit: &mut dyn Visit) {
        for (name, value) in &self.0 {
            let mut value_bytes = value.as_bytes().to_vec();

            if let Ok(parsed) = simd_json::from_slice::<serde_json::Value>(&mut value_bytes) {
                visit.visit_entry(name.as_value(), JsonValuable(parsed).as_value());
            } else {
                visit.visit_entry(name.as_value(), value.as_value());
            }
        }
    }
}

pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

pub fn host_args_to_span(
    level: &Level,
    name: &str,
    fields: Vec<(String, String)>,
) -> tracing::Span {
    if fields.is_empty() {
        match level {
            Level::Trace => tracing::trace_span!("_n", _n = name),
            Level::Debug => tracing::debug_span!("_n", _n = name),
            Level::Info => tracing::info_span!("_n", _n = name),
            Level::Warn => tracing::warn_span!("_n", _n = name),
            Level::Error => tracing::error_span!("_n", _n = name),
        }
    } else {
        #[cfg(tracing_unstable)]
        match level {
            Level::Trace => {
                tracing::trace_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
            Level::Debug => {
                tracing::debug_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
            Level::Info => {
                tracing::info_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
            Level::Warn => {
                tracing::warn_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
            Level::Error => {
                tracing::error_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
        }
        #[cfg(not(tracing_unstable))]
        match level {
            Level::Trace => {
                tracing::trace_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
            Level::Debug => {
                tracing::debug_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
            Level::Info => {
                tracing::info_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
            Level::Warn => {
                tracing::warn_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
            Level::Error => {
                tracing::error_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
        }
    }
}

pub fn host_args_to_event(level: &Level, message: &str, fields: Vec<(String, String)>) {
    if fields.is_empty() {
        match level {
            Level::Trace => tracing::trace!("{message}"),
            Level::Debug => tracing::debug!("{message}"),
            Level::Info => tracing::info!("{message}"),
            Level::Warn => tracing::warn!("{message}"),
            Level::Error => tracing::error!("{message}"),
        }
    } else {
        #[cfg(tracing_unstable)]
        match level {
            Level::Trace => tracing::trace!(
                _f = tracing::field::valuable(&GuestFields(fields)),
                "{message}"
            ),
            Level::Debug => tracing::debug!(
                _f = tracing::field::valuable(&GuestFields(fields)),
                "{message}"
            ),
            Level::Info => tracing::info!(
                _f = tracing::field::valuable(&GuestFields(fields)),
                "{message}"
            ),
            Level::Warn => tracing::warn!(
                _f = tracing::field::valuable(&GuestFields(fields)),
                "{message}"
            ),
            Level::Error => tracing::error!(
                _f = tracing::field::valuable(&GuestFields(fields)),
                "{message}"
            ),
        }

        #[cfg(not(tracing_unstable))]
        match level {
            Level::Trace => tracing::trace!(_f = display(&GuestFields(fields)), "{message}"),
            Level::Debug => tracing::debug!(_f = display(&GuestFields(fields)), "{message}"),
            Level::Info => tracing::info!(_f = display(&GuestFields(fields)), "{message}"),
            Level::Warn => tracing::warn!(_f = display(&GuestFields(fields)), "{message}"),
            Level::Error => tracing::error!(_f = display(&GuestFields(fields)), "{message}"),
        }
    }
}

#[expect(clippy::missing_panics_doc)]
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
        () = ctrl_c => {},
        () = terminate => {},
    }
}
