// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::OrdinaryTemplate;
use crate::query::QueryKind;
use anyhow::bail;
use hashbrown::HashMap;
use smallvec::SmallVec;

type CacheKeyRouteSegmentsQsParams = (
    String,
    Option<SmallVec<[String; 9]>>,
    Option<HashMap<String, String>>,
);

pub fn get_cache_key(
    template: &OrdinaryTemplate,
    host: &str,
    path: &str,
    params: Option<&str>,
) -> anyhow::Result<CacheKeyRouteSegmentsQsParams> {
    let mut cache_key = host.to_string();
    let mut route_segments = None;
    let mut qs_params = None;

    if let Some(queries) = &template.queries {
        let segments: SmallVec<[&str; 9]> = path.split('/').collect();
        route_segments = Some(segments.clone());

        let params =
            params.and_then(|p| serde_urlencoded::from_str::<HashMap<String, String>>(p).ok());
        qs_params.clone_from(&params);

        let mut cache_key_segments: Option<SmallVec<[String; 3]>> =
            template.stored_cache.then_some(SmallVec::new());
        let mut cache_key_params: Option<SmallVec<[(String, String); 5]>> = if template.stored_cache
        {
            params.is_some().then_some(SmallVec::new())
        } else {
            None
        };

        for (_, query_kind, ..) in queries {
            match query_kind {
                QueryKind::Param(key) => {
                    if let Some(params) = &params
                        && let Some(val) = params.get(key)
                    {
                        if let Some(ckp) = cache_key_params.as_mut() {
                            ckp.push((key.to_owned(), val.to_owned()));
                        }
                    } else {
                        bail!("param is not present");
                    }
                }
                QueryKind::Segment(pos, is_wildcard) => {
                    if pos <= &segments.len() {
                        let val = if *is_wildcard {
                            let mut out = String::new();

                            for (i, segment) in segments.iter().enumerate() {
                                if i == *pos {
                                    (*segment).clone_into(&mut out);
                                } else if i > *pos {
                                    out = format!("{out}/{segment}");
                                }
                            }

                            out
                        } else {
                            segments[*pos].to_string()
                        };

                        if let Some(cks) = cache_key_segments.as_mut() {
                            cks.push(val.clone());
                        }
                    } else {
                        bail!("position out of bounds for route");
                    }
                }
                _ => (),
            }
        }

        if cache_key_segments.is_some() || cache_key_params.is_some() {
            if let Some(segments) = cache_key_segments.as_mut() {
                segments.sort();

                for segment in segments {
                    cache_key.push_str(segment);
                }
            }

            if let Some(params) = cache_key_params.as_mut() {
                params.sort_by(|a, b| a.0.cmp(&b.0));

                for (key, val) in params {
                    cache_key.push_str(key);
                    cache_key.push_str(val);
                }
            }
        }
    }

    Ok((
        cache_key,
        route_segments.map(|v| {
            v.iter()
                .map(ToString::to_string)
                .collect::<SmallVec<[String; 9]>>()
        }),
        qs_params,
    ))
}
