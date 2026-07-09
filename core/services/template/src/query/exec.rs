use crate::OrdinaryTemplate;
use crate::query::{Query, QueryKind};
use anyhow::bail;
use bytes::Bytes;
use flexbuffers::{VectorBuilder, VectorReader};
use ordinary_types::Kind;
use std::str::FromStr;
use tracing::info_span;

#[allow(clippy::too_many_lines)]
pub fn v1(
    template: &OrdinaryTemplate,
    path: &str,
    claims: Option<&VectorReader<&[u8]>>,
    vec_builder: &mut VectorBuilder,
) -> anyhow::Result<()> {
    if let Some(queries) = &template.queries {
        let segments: Vec<&str> = path.split('/').collect();

        for (query, query_kind, includes) in queries {
            let kind = match query {
                Query::Model(_, _, kind, _, _) | Query::Content(_, _, kind) => kind,
                Query::ContentMulti(_) => &Kind::Void,
            };

            let indexed_val: Bytes = match query_kind {
                QueryKind::Param(..) => {
                    bail!("param queries are not supported for v1 templates");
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

                        match kind {
                            Kind::Uuid => {
                                let uuid = uuid::Uuid::from_str(&val)?;
                                Bytes::copy_from_slice(uuid.as_bytes())
                            }
                            _ => Bytes::copy_from_slice(val.as_bytes()),
                        }
                    } else {
                        bail!("position out of bounds for route");
                    }
                }
                QueryKind::Token(field_idx) => {
                    if let Some(claims) = claims {
                        let reader = claims.idx(*field_idx as usize);

                        match kind {
                            Kind::Uuid => Bytes::copy_from_slice(reader.as_blob().0),
                            Kind::String => Bytes::copy_from_slice(reader.as_str().as_bytes()),
                            _ => Bytes::new(),
                        }
                    } else {
                        bail!("no claims on query");
                    }
                }
                QueryKind::None => Bytes::new(),
            };

            let span = info_span!("storage");

            match query {
                Query::Content(def_idx, field_idx, _kind) => {
                    let content_obj = span.in_scope(|| {
                        let content_span = info_span!("content");

                        content_span.in_scope(|| {
                            template
                                .storage
                                .content
                                .get(*def_idx, *field_idx, &indexed_val)
                        })
                    })?;

                    let root = flexbuffers::Reader::get_root(&content_obj[..])?;

                    let mut fields_builder = vec_builder.start_vector();

                    for include in includes {
                        include.marry(&mut fields_builder, &root.as_vector())?;
                    }

                    fields_builder.end_vector();
                }
                Query::ContentMulti(def_idx) => {
                    let content_objs = span.in_scope(|| {
                        let content_span = info_span!("content");

                        content_span.in_scope(|| template.storage.content.list(*def_idx))
                    })?;

                    let root = flexbuffers::Reader::get_root(&content_objs[..])?;

                    let mut object_vector = vec_builder.start_vector();

                    for object in &root.as_vector() {
                        let obj_bytes = object.as_blob().0;

                        let object = flexbuffers::Reader::get_root(obj_bytes)?;

                        let mut fields_builder = object_vector.start_vector();

                        for include in includes {
                            include.marry(&mut fields_builder, &object.as_vector())?;
                        }

                        fields_builder.end_vector();
                    }

                    object_vector.end_vector();
                }
                Query::Model(model_kind, field_idx, _kind, ref_depth, expression) => {
                    if let Some(exp) = expression {
                        let items = span.in_scope(|| {
                            template.storage.model.query_model(
                                *model_kind,
                                *field_idx,
                                exp.as_byte(),
                                &indexed_val,
                                ref_depth,
                                None,
                            )
                        })?;

                        let root = flexbuffers::Reader::get_root(&items[..])?;

                        let mut item_builder = vec_builder.start_vector();

                        for item in &root.as_vector() {
                            let mut fields_builder = item_builder.start_vector();

                            for include in includes {
                                include.marry(&mut fields_builder, &item.as_vector())?;
                            }

                            fields_builder.end_vector();
                        }

                        item_builder.end_vector();
                    } else {
                        let model_item = span.in_scope(|| {
                            template.storage.model.get_model(
                                *model_kind,
                                *field_idx,
                                &indexed_val,
                                ref_depth,
                                None,
                            )
                        })?;

                        let root = flexbuffers::Reader::get_root(&model_item[..])?;

                        let mut fields_builder = vec_builder.start_vector();

                        for include in includes {
                            include.marry(&mut fields_builder, &root.as_vector())?;
                        }

                        fields_builder.end_vector();
                    }
                }
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
pub fn v2(
    template: &OrdinaryTemplate,
    path: &str,
    params: Option<&String>,
    claims: Option<&VectorReader<&[u8]>>,
    vec_content_builder: &mut VectorBuilder,
    vec_model_builder: &mut VectorBuilder,
) -> anyhow::Result<(bool, bool)> {
    let mut has_content = false;
    let mut has_models = false;

    if let Some(queries) = &template.queries {
        for (query, query_kind, includes) in queries {
            let kind = match query {
                Query::Model(_, _, kind, _, _) | Query::Content(_, _, kind) => kind,
                Query::ContentMulti(_) => &Kind::Void,
            };

            let predicate = match query_kind {
                QueryKind::Param(key) => {
                    let mut predicate = Bytes::new();

                    if let Some(params) = &params {
                        let params: Vec<(String, String)> = serde_urlencoded::from_str(params)?;

                        for (k, v) in &params {
                            if k == key {
                                predicate = match kind {
                                    Kind::Uuid => {
                                        let uuid = uuid::Uuid::from_str(v)?;
                                        Bytes::copy_from_slice(uuid.as_bytes())
                                    }
                                    // todo: handle all kinds
                                    _ => Bytes::copy_from_slice(v.as_bytes()),
                                };

                                break;
                            }
                        }
                    }

                    predicate
                }
                QueryKind::Segment(pos, is_wildcard) => {
                    let segments: Vec<&str> = path.split('/').collect();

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

                        match kind {
                            Kind::Uuid => {
                                let uuid = uuid::Uuid::from_str(&val)?;
                                Bytes::copy_from_slice(uuid.as_bytes())
                            }
                            // todo: handle all kinds
                            _ => Bytes::copy_from_slice(val.as_bytes()),
                        }
                    } else {
                        bail!("position out of bounds for route");
                    }
                }
                QueryKind::Token(field_idx) => {
                    if let Some(claims) = claims {
                        let reader = claims.idx(*field_idx as usize);

                        match kind {
                            Kind::Uuid => Bytes::copy_from_slice(reader.as_blob().0),
                            Kind::String => Bytes::copy_from_slice(reader.as_str().as_bytes()),
                            // todo: handle all kinds
                            _ => Bytes::new(),
                        }
                    } else {
                        bail!("no claims on query");
                    }
                }
                QueryKind::None => Bytes::new(),
            };

            let span = info_span!("storage");

            match query {
                Query::Content(def_idx, field_idx, _kind) => {
                    let content_obj = span.in_scope(|| {
                        let content_span = info_span!("content");

                        content_span.in_scope(|| {
                            template
                                .storage
                                .content
                                .get(*def_idx, *field_idx, &predicate)
                        })
                    })?;

                    let root = flexbuffers::Reader::get_root(&content_obj[..])?;

                    let mut fields_builder = vec_content_builder.start_vector();
                    has_content = true;

                    for include in includes {
                        include.marry(&mut fields_builder, &root.as_vector())?;
                    }

                    fields_builder.end_vector();
                }
                Query::ContentMulti(def_idx) => {
                    let content_objs = span.in_scope(|| {
                        let content_span = info_span!("content");

                        content_span.in_scope(|| template.storage.content.list(*def_idx))
                    })?;

                    let root = flexbuffers::Reader::get_root(&content_objs[..])?;

                    let mut object_vector = vec_content_builder.start_vector();
                    has_content = true;

                    for object in &root.as_vector() {
                        let obj_bytes = object.as_blob().0;

                        let object = flexbuffers::Reader::get_root(obj_bytes)?;

                        let mut fields_builder = object_vector.start_vector();

                        for include in includes {
                            include.marry(&mut fields_builder, &object.as_vector())?;
                        }

                        fields_builder.end_vector();
                    }

                    object_vector.end_vector();
                }
                Query::Model(model_kind, field_idx, _kind, ref_depth, expression) => {
                    if let Some(exp) = expression {
                        let items = span.in_scope(|| {
                            template.storage.model.query_model(
                                *model_kind,
                                *field_idx,
                                exp.as_byte(),
                                &predicate,
                                ref_depth,
                                None,
                            )
                        })?;

                        let root = flexbuffers::Reader::get_root(&items[..])?;

                        let mut item_builder = vec_model_builder.start_vector();
                        has_models = true;

                        for item in &root.as_vector() {
                            let mut fields_builder = item_builder.start_vector();

                            for include in includes {
                                include.marry(&mut fields_builder, &item.as_vector())?;
                            }

                            fields_builder.end_vector();
                        }

                        item_builder.end_vector();
                    } else {
                        let model_item = span.in_scope(|| {
                            template.storage.model.get_model(
                                *model_kind,
                                *field_idx,
                                &predicate,
                                ref_depth,
                                None,
                            )
                        })?;

                        let root = flexbuffers::Reader::get_root(&model_item[..])?;

                        let mut fields_builder = vec_model_builder.start_vector();
                        has_models = true;

                        for include in includes {
                            include.marry(&mut fields_builder, &root.as_vector())?;
                        }

                        fields_builder.end_vector();
                    }
                }
            }
        }
    }
    Ok((has_content, has_models))
}
