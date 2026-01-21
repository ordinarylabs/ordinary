use axum::body::Bytes;
use axum::extract::{MatchedPath, Path, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect};
use axum_extra::extract::CookieJar;
use std::hash::Hasher;
use std::io::Write;
use std::sync::Arc;
use std::time::SystemTime;

use arrayvec::ArrayVec;
use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use brotli::enc::BrotliEncoderParams;
use chrono::{DateTime, Utc};
use flate2::{
    Compression,
    write::{GzEncoder, ZlibEncoder},
};
use hyper::HeaderMap;
use ordinary_config::{CompressionAlgorithm, HttpEtagAlgorithm, XXH3Variation};
use ordinary_storage::{CacheCompression, CacheDependency, CacheRead, CacheWrite};
use ordinary_template::Template;

fn check_if_none_match<'a>(req: &'a Request, etag: &'a str) -> Option<&'a str> {
    if let Some(if_none_match) = req.headers().get(header::IF_NONE_MATCH)
        && let Ok(if_none_match_str) = if_none_match.to_str()
    {
        if if_none_match_str.len() < 11 {
            return None;
        }

        if (etag.len() == 23
            || etag.len() == 12
            || if_none_match_str.len() == 22
            || if_none_match_str.len() == 11)
            && if_none_match_str == etag
        {
            return Some(etag);
        }

        if &if_none_match_str[..if_none_match_str.len() - 1] == etag {
            Some(if_none_match_str)
        } else {
            None
        }
    } else {
        None
    }
}

fn insert_headers(
    template: &Template,
    header_map: &mut HeaderMap,
    etag: &str,
    last_modified: &str,
    include_mime: bool,
) {
    if let Ok(etag) = HeaderValue::from_str(etag) {
        header_map.insert(header::ETAG, etag);
    }

    if let Ok(last_modified) = HeaderValue::from_str(last_modified) {
        header_map.insert(header::LAST_MODIFIED, last_modified);
    }

    if let Some(cache_control) = &template.cache_control
        && let Ok(cache_control) = HeaderValue::from_str(cache_control.as_str())
    {
        header_map.insert(header::CACHE_CONTROL, cache_control);
    }

    if let Some(cache) = &template.config.cache
        && let Some(http_cache) = &cache.http
        && let Some(expires_s) = http_cache.expires
    {
        let now = SystemTime::now();
        if let Some(future) = now.checked_add(std::time::Duration::from_secs(expires_s))
            && let Ok(duration_since) = future.duration_since(SystemTime::UNIX_EPOCH)
            && let Ok(future_s) = i64::try_from(duration_since.as_secs())
            && let Some(datetime) = DateTime::<Utc>::from_timestamp(future_s, 0)
        {
            let mut date_string = String::new();
            let formatted = datetime.format("%a, %d %b %Y %H:%M:%S GMT");

            if formatted.write_to(&mut date_string).is_ok()
                && let Ok(expires) = HeaderValue::from_str(date_string.as_str())
            {
                header_map.insert(header::EXPIRES, expires);
            }
        }
    }

    if include_mime && let Ok(mime) = HeaderValue::from_str(template.config.mime.as_str()) {
        header_map.insert(CONTENT_TYPE, mime);
    }
}

#[allow(clippy::too_many_lines)]
pub async fn get(
    State(state): State<Arc<crate::server::AppState>>,
    jar: CookieJar,
    matched_path: MatchedPath,
    req: Request,
) -> Result<impl IntoResponse, (StatusCode, Redirect)> {
    let span = tracing::info_span!(
        "template",
        i = tracing::field::Empty,
        nm = tracing::field::Empty,
    );

    span.in_scope(|| {
        let params = req.uri().query().map(ToString::to_string);

        let token: Vec<u8>;
        let mut claims = None;

        if let Some(idx) = state.template_route_map.get(matched_path.as_str()) {
            if let Some(template) = state.templates.get(*idx) {
                span.record("i", template.idx);
                span.record("nm", &template.config.name);

                if let Some(_check) = &template.config.protected {
                    let cookie_name = if state.secure_cookies {
                        "__Host-ORDINARY-ACCESS-TOKEN"
                    } else {
                        "ORDINARY-ACCESS-TOKEN"
                    };

                    token = if let Some(token) = jar.get(cookie_name) {
                        if let Ok(token) = b64.decode(token.value()) {
                            token
                        } else {
                            return Err((StatusCode::UNAUTHORIZED, Redirect::to("/access")));
                        }
                    } else {
                        return Err((StatusCode::UNAUTHORIZED, Redirect::to("/access")));
                    };

                    match state.auth.verify_access_token(&token) {
                        Ok((_account, real_claims)) => {
                            claims = Some(real_claims);
                        }
                        Err(_) => {
                            return Err((StatusCode::UNAUTHORIZED, Redirect::to("/access")));
                        }
                    }
                }

                let mut compression_opts = ArrayVec::<CacheCompression, 4>::new();

                let mut header_map = HeaderMap::new();
                let cache_span = tracing::info_span!("cache");

                // todo: normalize and join query for refs that are included in config.
                //
                // todo: including every permutation of the QueryString would lead to
                // todo: unnecessary cache duplicates.
                let path_and_query = req.uri().path();

                if let Some(cache) = &template.config.cache
                    && let Some(stored_cache) = &cache.stored
                {
                    cache_span.in_scope(|| {
                        if let Some(compression) = &stored_cache.compression
                            && let Some(compressions) = req.headers().get(header::ACCEPT_ENCODING)
                            && let Ok(compressions_str) = compressions.to_str()
                        {
                            for compression in compression {
                                match compression {
                                    CompressionAlgorithm::Brotli => {
                                        if compressions_str.contains("br") {
                                            compression_opts.push(CacheCompression::Brotli);
                                        }
                                    }
                                    CompressionAlgorithm::Deflate => {
                                        if compressions_str.contains("deflate") {
                                            compression_opts.push(CacheCompression::Deflate);
                                        }
                                    }
                                    CompressionAlgorithm::Zstd { level } => {
                                        if compressions_str.contains("zstd") {
                                            compression_opts
                                                .push(CacheCompression::Zstd { level: *level });
                                        }
                                    }
                                    CompressionAlgorithm::Gzip => {
                                        if compressions_str.contains("gzip") {
                                            compression_opts.push(CacheCompression::Gzip);
                                        }
                                    }
                                }
                            }
                        }
                    });

                    if let Ok(Some((hit, compression))) = cache_span.in_scope(|| {
                        state.storage.cache.check_cache(
                            &CacheRead::Template,
                            &compression_opts,
                            template.idx,
                            path_and_query,
                        )
                    }) && let Ok(root) = flexbuffers::Reader::get_root(hit.as_ref())
                    {
                        let root_vec = root.as_vector();

                        let etag = root_vec.idx(1).as_str();
                        let last_modified = root_vec.idx(2).as_str();

                        insert_headers(template, &mut header_map, etag, last_modified, true);

                        return if let Some(etag) = check_if_none_match(&req, etag)
                            && let Ok(etag_header) = HeaderValue::from_str(etag)
                        {
                            header_map.insert(header::ETAG, etag_header);

                            Ok((StatusCode::NOT_MODIFIED, header_map).into_response())
                        } else if let Some(if_modified_since) =
                            req.headers().get(header::IF_MODIFIED_SINCE)
                            && let Ok(if_modified_since_str) = if_modified_since.to_str()
                            && let Ok(if_modified_since_dt) = chrono::NaiveDateTime::parse_from_str(
                                if_modified_since_str,
                                "%a, %d %b %Y %H:%M:%S GMT",
                            )
                            && let Ok(last_modified_dt) = chrono::NaiveDateTime::parse_from_str(
                                last_modified,
                                "%a, %d %b %Y %H:%M:%S GMT",
                            )
                            && if_modified_since_dt.and_utc().timestamp()
                                >= last_modified_dt.and_utc().timestamp()
                        {
                            Ok((StatusCode::NOT_MODIFIED, header_map).into_response())
                        } else {
                            if let Some(compression) = compression {
                                header_map.insert(
                                    header::CONTENT_ENCODING,
                                    HeaderValue::from_static(compression.as_str()),
                                );
                            }

                            let res = root_vec.idx(3).as_blob();

                            Ok((StatusCode::OK, header_map, Bytes::copy_from_slice(res.0))
                                .into_response())
                        };
                    }
                }

                match template.render(req.uri().path().into(), params.clone(), None, None, &claims)
                {
                    Ok(mut res) => {
                        let mut etag = cache_span.in_scope(|| {
                            if let Some(cache) = &template.config.cache
                                && let Some(http_cache) = &cache.http
                                && let Some(etag_config) = &http_cache.etag
                                && let Some(etag_alg) = &etag_config.alg
                            {
                                match etag_alg {
                                    HttpEtagAlgorithm::XXH3(variation) => match variation {
                                        XXH3Variation::Bit64 => b64.encode(
                                            xxhash_rust::xxh3::xxh3_64(res.as_ref()).to_be_bytes(),
                                        ),
                                        XXH3Variation::Bit128 => b64.encode(
                                            xxhash_rust::xxh3::xxh3_128(res.as_ref()).to_be_bytes(),
                                        ),
                                    },
                                    HttpEtagAlgorithm::Rustc => {
                                        let mut hasher = rustc_hash::FxHasher::default();
                                        hasher.write(res.as_ref());

                                        b64.encode(hasher.finish().to_be_bytes())
                                    }
                                    HttpEtagAlgorithm::Blake3 => {
                                        b64.encode(&blake3::hash(res.as_ref()).as_bytes()[0..16])
                                    }
                                }
                            } else {
                                b64.encode(xxhash_rust::xxh3::xxh3_64(res.as_ref()).to_be_bytes())
                            }
                        });

                        let mut last_modified = String::new();
                        let formatted = Utc::now().format("%a, %d %b %Y %H:%M:%S GMT");

                        if let Err(err) = formatted.write_to(&mut last_modified) {
                            tracing::error!(%err, "failed to write formatted date");
                        }

                        let last_modified_str = last_modified.as_str();

                        let mut cache_compression = None;

                        if let Some(cache) = &template.config.cache
                            && let Some(stored_cache) = &cache.stored
                        {
                            cache_span.in_scope(|| {
                                if let Some(compression) = compression_opts.first() {
                                    match compression {
                                        CacheCompression::Gzip => {
                                            let mut encoder =
                                                GzEncoder::new(Vec::new(), Compression::default());

                                            match encoder.write_all(res.as_ref()) {
                                                Ok(()) => match encoder.finish() {
                                                    Ok(compressed) => {
                                                        res = Bytes::copy_from_slice(
                                                            compressed.as_slice(),
                                                        );
                                                    }
                                                    Err(err) => tracing::error!(%err),
                                                },
                                                Err(err) => tracing::error!(%err),
                                            }
                                        }
                                        CacheCompression::Zstd { level } => {
                                            match zstd::stream::encode_all(
                                                std::io::Cursor::new(res.as_ref()),
                                                i32::from(*level),
                                            ) {
                                                Ok(compressed) => {
                                                    res = Bytes::copy_from_slice(
                                                        compressed.as_slice(),
                                                    );
                                                }
                                                Err(err) => tracing::error!(%err),
                                            }
                                        }
                                        CacheCompression::Brotli => {
                                            let mut compressed = Vec::new();

                                            let params = BrotliEncoderParams::default();
                                            match brotli::enc::BrotliCompress(
                                                &mut res.as_ref(),
                                                &mut compressed,
                                                &params,
                                            ) {
                                                Ok(_) => {
                                                    res = Bytes::copy_from_slice(
                                                        compressed.as_slice(),
                                                    );
                                                }
                                                Err(err) => tracing::error!(%err),
                                            }
                                        }
                                        CacheCompression::Deflate => {
                                            let mut encoder = ZlibEncoder::new(
                                                Vec::new(),
                                                Compression::default(),
                                            );

                                            match encoder.write_all(res.as_ref()) {
                                                Ok(()) => match encoder.finish() {
                                                    Ok(compressed) => {
                                                        res = Bytes::copy_from_slice(
                                                            compressed.as_slice(),
                                                        );
                                                    }
                                                    Err(err) => tracing::error!(%err),
                                                },
                                                Err(err) => tracing::error!(%err),
                                            }
                                        }
                                    }

                                    cache_compression = Some(compression);
                                    etag.push(compression.as_char());
                                }

                                if let Err(err) = state.storage.cache.write_cache(
                                    CacheWrite::Template(etag.as_str(), last_modified_str, &res),
                                    cache_compression,
                                    template.idx,
                                    stored_cache,
                                    path_and_query,
                                    // todo: pass in `Model` dependency UUIDs
                                    if template.config.content.is_some() {
                                        vec![CacheDependency::Content]
                                    } else {
                                        vec![]
                                    },
                                ) {
                                    tracing::error!(%err, "failed to write to cache");
                                }
                            });
                        }

                        let etag_str = etag.as_str();

                        insert_headers(
                            template,
                            &mut header_map,
                            etag_str,
                            last_modified_str,
                            true,
                        );

                        return if let Some(etag) = check_if_none_match(&req, etag_str)
                            && let Ok(etag_header) = HeaderValue::from_str(etag)
                        {
                            header_map.insert(header::ETAG, etag_header);

                            Ok((StatusCode::NOT_MODIFIED, header_map).into_response())
                        } else {
                            if let Some(compression) = cache_compression {
                                header_map.insert(
                                    header::CONTENT_ENCODING,
                                    HeaderValue::from_static(compression.as_str()),
                                );
                            }

                            Ok((StatusCode::OK, header_map, res).into_response())
                        };
                    }
                    Err(err) => tracing::error!("{err}"),
                }
            }
        } else {
            tracing::warn!("no template for route '{:?}'", matched_path);
        }

        if let Some(idx) = state.error_template_idx
            && let Some(err_template) = state.templates.get(idx as usize)
        {
            match err_template.render(
                "/error".into(),
                params,
                Some(("no template for this route".into(), 404)),
                None,
                &claims,
            ) {
                Ok(res) => {
                    return Ok((
                        StatusCode::NOT_FOUND,
                        [(CONTENT_TYPE, err_template.config.mime.as_str())],
                        res,
                    )
                        .into_response());
                }
                Err(err) => tracing::error!("{err}"),
            }
        }

        Ok((
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, "text/plain")],
            Bytes::copy_from_slice(b"no template for the specified route"),
        )
            .into_response())
    })
}

pub async fn query(
    State(state): State<Arc<crate::server::AppState>>,
    Path((idx, path)): Path<(u8, String)>,
    req: Request,
) -> impl IntoResponse {
    let span = tracing::info_span!(
        "template",
        i = tracing::field::Empty,
        nm = tracing::field::Empty,
    );

    span.in_scope(|| {
        let token: Vec<u8>;
        let mut claims = None;

        if let Some(template) = state.templates.get(idx as usize) {
            span.record("i", template.idx);
            span.record("nm", &template.config.name);

            if let Some(_check) = &template.config.protected
                && let Some(val) = req.headers().get("authorization")
                && let Ok(str_val) = val.to_str()
                && let Some(b64_token) = str_val.strip_prefix("Bearer ")
                && let Ok(t) = b64.decode(b64_token)
            {
                token = t;
                match state.auth.verify_access_token(&token) {
                    Ok((_account, real_claims)) => {
                        // todo: validate claims against the `_check`
                        claims = Some(real_claims);
                    }
                    Err(err) => {
                        tracing::error!("{err}");
                        return (
                            StatusCode::UNAUTHORIZED,
                            Bytes::copy_from_slice(b"unauthorized"),
                        )
                            .into_response();
                    }
                }
            }

            let params = req.uri().query().map(ToString::to_string);

            match template.query(path, params, None, None, &claims) {
                Ok(res) => {
                    let mut header_map = HeaderMap::new();

                    let etag = if let Some(cache) = &template.config.cache
                        && let Some(http_cache) = &cache.http
                        && let Some(etag_config) = &http_cache.etag
                        && let Some(etag_alg) = &etag_config.alg
                    {
                        match etag_alg {
                            HttpEtagAlgorithm::XXH3(variation) => match variation {
                                XXH3Variation::Bit64 => b64
                                    .encode(xxhash_rust::xxh3::xxh3_64(res.as_ref()).to_be_bytes()),
                                XXH3Variation::Bit128 => b64.encode(
                                    xxhash_rust::xxh3::xxh3_128(res.as_ref()).to_be_bytes(),
                                ),
                            },
                            HttpEtagAlgorithm::Rustc => {
                                let mut hasher = rustc_hash::FxHasher::default();
                                hasher.write(res.as_ref());

                                b64.encode(hasher.finish().to_be_bytes())
                            }
                            HttpEtagAlgorithm::Blake3 => {
                                b64.encode(&blake3::hash(res.as_ref()).as_bytes()[0..16])
                            }
                        }
                    } else {
                        b64.encode(xxhash_rust::xxh3::xxh3_64(res.as_ref()).to_be_bytes())
                    };

                    let etag_str = etag.as_str();

                    let mut last_modified = String::new();
                    let formatted = Utc::now().format("%a, %d %b %Y %H:%M:%S GMT");

                    if let Err(err) = formatted.write_to(&mut last_modified) {
                        tracing::error!(%err, "failed to write formatted date");
                    }

                    insert_headers(
                        template,
                        &mut header_map,
                        etag_str,
                        last_modified.as_str(),
                        false,
                    );

                    return if let Some(etag) = check_if_none_match(&req, etag_str)
                        && let Ok(etag_header) = HeaderValue::from_str(etag)
                    {
                        header_map.insert(header::ETAG, etag_header);

                        (StatusCode::NOT_MODIFIED, header_map).into_response()
                    } else {
                        (StatusCode::OK, header_map, res).into_response()
                    };
                }
                Err(err) => {
                    tracing::error!("{err}");
                }
            }
        } else {
            tracing::warn!("no template for index '{idx}'");
        }
        (StatusCode::NOT_FOUND, Bytes::copy_from_slice(b"not found")).into_response()
    })
}
