// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::query::{Include, Query, QueryKind};
use anyhow::bail;
use hashbrown::HashMap;
use ordinary_config::{
    AuthConfig, ContentDefinition, Global, ModelConfig, QueryExpression, TemplateConfig,
    TemplateRefField, TemplateRefFieldBind,
};
use ordinary_types::{Field, Kind};
use std::collections::BTreeMap;

#[allow(
    clippy::too_many_lines,
    clippy::type_complexity,
    clippy::cast_possible_truncation,
    clippy::missing_panics_doc
)]
pub fn construct(
    globals_list: Option<&Vec<Global>>,
    config: &TemplateConfig,
    auth_config: Option<&AuthConfig>,
    model_map: &HashMap<String, ModelConfig>,
    content_map: &HashMap<String, ContentDefinition>,
    is_error: bool,
    is_totp: bool,
) -> anyhow::Result<(Vec<(Query, QueryKind, Vec<Include>)>, Kind)> {
    let template_route = config.route_validated();

    let mut queries = vec![];

    let mut content_fields = vec![];
    let mut model_fields = vec![];

    if let Some(content_refs) = &config.content {
        let mut content_refs = content_refs.clone();
        content_refs.sort_by_key(|f| f.idx);

        for (i, content_ref) in content_refs.iter().enumerate() {
            if let Some(content_def) = content_map.get(&content_ref.name) {
                let mut def_fields_map = BTreeMap::new();

                for field in &content_def.fields {
                    def_fields_map.insert(field.name.clone(), field);
                }

                let include_fields = Include::build_for_content(content_def, content_ref)?;

                let content_kind = Kind::Object {
                    name: content_ref.name.clone(),
                    fields: build_fields_for_query(&include_fields),
                };

                content_fields.push(Field {
                    idx: i as u8,
                    name: content_ref.all.clone().unwrap_or(content_ref.name.clone()),
                    kind: if content_ref.all.is_some() {
                        Kind::List {
                            kind: Box::new(content_kind),
                        }
                    } else {
                        content_kind
                    },
                    ..Default::default()
                });

                if content_ref.all.is_some() {
                    queries.push((
                        content_ref.idx,
                        Query::ContentMulti(content_def.idx),
                        QueryKind::None,
                        include_fields.clone(),
                    ));
                } else {
                    let mut ref_fields = content_ref.fields.clone().unwrap_or(vec![]);

                    if let Some(predicate) = &content_ref.predicate {
                        for (name, bind) in predicate {
                            ref_fields.push(TemplateRefField {
                                name: name.to_owned(),
                                bind: Some(bind.to_owned()),
                                ..Default::default()
                            });
                        }
                    }

                    for ref_field in &ref_fields {
                        if let Some(binding) = &ref_field.bind
                            && let Some(def_field) = def_fields_map.get(&ref_field.name)
                        {
                            match binding {
                                TemplateRefFieldBind::Param { key, expression: _ } => {
                                    queries.push((
                                        content_ref.idx,
                                        Query::Content(
                                            content_def.idx,
                                            def_field.idx,
                                            def_field.kind.clone(),
                                        ),
                                        QueryKind::Param(key.to_owned()),
                                        include_fields.clone(),
                                    ));
                                }
                                TemplateRefFieldBind::Segment {
                                    name,
                                    expression: _,
                                } => {
                                    let mut path_pos = None;

                                    for (i, segment) in template_route.split('/').enumerate() {
                                        if segment == format!("{{{name}}}") {
                                            path_pos = Some((i, name.starts_with('*')));
                                        }
                                    }

                                    if let Some((path_pos, is_wildcard)) = path_pos {
                                        queries.push((
                                            content_ref.idx,
                                            Query::Content(
                                                content_def.idx,
                                                def_field.idx,
                                                def_field.kind.clone(),
                                            ),
                                            QueryKind::Segment(path_pos, is_wildcard),
                                            include_fields.clone(),
                                        ));
                                    } else {
                                        bail!(
                                            "cannot bind to segment {{{name}}} as it is not present in the route"
                                        );
                                    }
                                }
                                TemplateRefFieldBind::Token {
                                    field,
                                    expression: _,
                                } => {
                                    let mut auth_field_idx = None;

                                    if let Some(auth_config) = auth_config {
                                        for auth_field in &auth_config.access_token.claims {
                                            if &auth_field.name == field {
                                                auth_field_idx = Some(auth_field.idx);
                                            }
                                        }

                                        if let Some(idx) = auth_field_idx {
                                            queries.push((
                                                content_ref.idx,
                                                Query::Content(
                                                    content_def.idx,
                                                    def_field.idx,
                                                    def_field.kind.clone(),
                                                ),
                                                QueryKind::Token(idx),
                                                include_fields.clone(),
                                            ));
                                        } else {
                                            bail!("auth field {field} does not exist");
                                        }
                                    } else {
                                        bail!("auth does not exist");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(model_refs) = &config.models {
        let mut model_refs = model_refs.clone();
        model_refs.sort_by_key(|f| f.idx);

        for (i, model_ref) in model_refs.iter().enumerate() {
            if let Some(model_config) = model_map.get(&model_ref.name) {
                let mut model_config_fields_map = BTreeMap::new();

                let mut model_config = (*model_config).clone();

                let uuid_field = Field {
                    idx: 0,
                    name: "uuid".into(),
                    kind: Kind::Uuid,
                    indexed: Some(true),
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                };

                let mut new_fields = model_config.fields.clone();
                new_fields.splice(0..0, vec![uuid_field]);

                model_config.fields = new_fields;

                for field in &model_config.fields {
                    model_config_fields_map.insert(field.name.clone(), field);
                }

                let (include_fields, ref_depth) =
                    Include::build_for_model(&model_config, model_ref, model_map)?;

                let mut is_many = false;

                let mut ref_fields = model_ref.fields.clone().unwrap_or(vec![]);

                if let Some(predicate) = &model_ref.predicate {
                    for (name, bind) in predicate {
                        ref_fields.push(TemplateRefField {
                            name: name.to_owned(),
                            bind: Some(bind.to_owned()),
                            ..Default::default()
                        });
                    }
                }

                for ref_field in ref_fields {
                    if let Some(config_field) = model_config_fields_map.get(&ref_field.name)
                        && let Some(binding) = &ref_field.bind
                    {
                        match binding {
                            TemplateRefFieldBind::Param { key, expression } => {
                                if !is_many {
                                    is_many = expression.is_some();
                                }

                                let exp = map_expressions(expression.as_ref());

                                queries.push((
                                    model_ref.idx,
                                    Query::Model(
                                        model_config.idx,
                                        config_field.idx,
                                        config_field.kind.clone(),
                                        ref_depth.clone(),
                                        exp,
                                    ),
                                    QueryKind::Param(key.to_owned()),
                                    include_fields.clone(),
                                ));
                            }
                            TemplateRefFieldBind::Segment { name, expression } => {
                                if !is_many {
                                    is_many = expression.is_some();
                                }

                                let mut path_pos = None;

                                for (i, segment) in template_route.split('/').enumerate() {
                                    if segment == format!("{{{name}}}") {
                                        path_pos = Some((i, name.starts_with('*')));
                                    }
                                }

                                let exp = map_expressions(expression.as_ref());

                                if let Some((path_pos, is_wildcard)) = path_pos {
                                    queries.push((
                                        model_ref.idx,
                                        Query::Model(
                                            model_config.idx,
                                            config_field.idx,
                                            config_field.kind.clone(),
                                            ref_depth.clone(),
                                            exp,
                                        ),
                                        QueryKind::Segment(path_pos, is_wildcard),
                                        include_fields.clone(),
                                    ));
                                } else {
                                    bail!(
                                        "cannot bind to segment {{{name}}} as it is not present in the route"
                                    );
                                }
                            }
                            TemplateRefFieldBind::Token { field, expression } => {
                                if !is_many {
                                    is_many = expression.is_some();
                                }

                                let mut auth_field_idx = None;

                                if let Some(auth_config) = auth_config {
                                    for auth_field in &auth_config.access_token.claims {
                                        if &auth_field.name == field {
                                            auth_field_idx = Some(auth_field.idx);
                                        }
                                    }
                                } else {
                                    bail!("auth does not exist");
                                }

                                let exp = map_expressions(expression.as_ref());

                                if let Some(idx) = auth_field_idx {
                                    queries.push((
                                        model_ref.idx,
                                        Query::Model(
                                            model_config.idx,
                                            config_field.idx,
                                            config_field.kind.clone(),
                                            ref_depth.clone(),
                                            exp,
                                        ),
                                        QueryKind::Token(idx),
                                        include_fields.clone(),
                                    ));
                                } else {
                                    bail!("auth field {field} does not exist");
                                }
                            }
                        }
                    }
                }

                let model_kind = Kind::Object {
                    name: model_ref.name.clone(),
                    fields: build_fields_for_query(&include_fields),
                };

                model_fields.push(Field {
                    idx: i as u8,
                    name: if is_many {
                        format!("{}s", model_ref.name)
                    } else {
                        model_ref.name.clone()
                    },
                    kind: if is_many {
                        Kind::List {
                            kind: Box::new(model_kind),
                        }
                    } else {
                        model_kind
                    },
                    ..Default::default()
                });
            }
        }
    }

    queries.sort_by_key(|a| a.0);
    let mut queries = queries
        .iter()
        .map(|(_, q, qk, i)| (q.clone(), qk.clone(), i.clone()))
        .collect::<Vec<_>>();

    queries.shrink_to_fit();

    let mut input_fields = vec![
        Field {
            name: "domain".into(),
            kind: Kind::String,
            idx: 0,
            ..Default::default()
        },
        Field {
            name: "version".into(),
            kind: Kind::String,
            idx: 1,
            ..Default::default()
        },
        Field {
            name: "canonical".into(),
            kind: Kind::String,
            idx: 2,
            ..Default::default()
        },
        Field {
            name: "host".into(),
            kind: Kind::String,
            idx: 3,
            ..Default::default()
        },
    ];

    let mut idx = 4;

    if let Some(globals_list) = &globals_list {
        input_fields.push(Field {
            name: "globals".into(),
            idx,
            kind: Kind::Object {
                name: "globals".into(),
                fields: globals_list
                    .iter()
                    .enumerate()
                    .map(|(i, g)| Field {
                        idx: i as u8,
                        name: g.name.clone(),
                        kind: g.kind.clone(),
                        ..Default::default()
                    })
                    .collect::<Vec<_>>(),
            },
            ..Default::default()
        });

        idx += 1;
    }

    if let Some(template_fields) = &config.fields {
        input_fields.push(Field {
            name: "fields".into(),
            idx,
            kind: Kind::Object {
                name: "fields".into(),
                fields: template_fields
                    .iter()
                    .enumerate()
                    .map(|(i, tf)| Field {
                        idx: i as u8,
                        name: tf.name.clone(),
                        kind: tf.kind.clone(),
                        ..Default::default()
                    })
                    .collect::<Vec<_>>(),
            },
            ..Default::default()
        });

        idx += 1;
    }

    if !content_fields.is_empty() {
        input_fields.push(Field {
            name: "content".into(),
            idx,
            kind: Kind::Object {
                name: "content".into(),
                fields: content_fields,
            },
            ..Default::default()
        });

        idx += 1;
    }

    if !model_fields.is_empty() {
        input_fields.push(Field {
            name: "models".into(),
            idx,
            kind: Kind::Object {
                name: "models".into(),
                fields: model_fields,
            },
            ..Default::default()
        });

        idx += 1;
    }

    if is_error {
        input_fields.push(Field {
            name: "error".into(),
            idx,
            kind: Kind::Object {
                name: "error".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "message".into(),
                        kind: Kind::String,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "code".into(),
                        kind: Kind::U16,
                        ..Default::default()
                    },
                ],
            },
            ..Default::default()
        });

        idx += 1;
    }

    if is_totp {
        input_fields.push(Field {
            name: "totp".into(),
            idx,
            kind: Kind::Object {
                name: "totp".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "qr_code".into(),
                        kind: Kind::String,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "account".into(),
                        kind: Kind::String,
                        ..Default::default()
                    },
                    Field {
                        idx: 2,
                        name: "reqovery_codes".into(),
                        kind: Kind::List {
                            kind: Box::new(Kind::String),
                        },
                        ..Default::default()
                    },
                ],
            },
            ..Default::default()
        });
    }

    let input_kind = Kind::Object {
        name: "input".into(),
        fields: input_fields,
    };

    Ok((queries, input_kind))
}

fn map_expressions(
    expression: Option<&QueryExpression>,
) -> Option<ordinary_storage::QueryExpression> {
    match expression {
        Some(exp) => match exp {
            QueryExpression::Gte => Some(ordinary_storage::QueryExpression::Gte),
            QueryExpression::Lte => Some(ordinary_storage::QueryExpression::Lte),
            QueryExpression::Gt => Some(ordinary_storage::QueryExpression::Gt),
            QueryExpression::Lt => Some(ordinary_storage::QueryExpression::Lt),
            QueryExpression::Eq => Some(ordinary_storage::QueryExpression::Eq),
            QueryExpression::BeginsWith => Some(ordinary_storage::QueryExpression::BeginsWith),
        },
        None => None,
    }
}

#[allow(clippy::cast_possible_truncation)]
fn build_fields_for_query(include_fields: &[Include]) -> Vec<Field> {
    let mut query_fields = vec![];

    for (i, include_field) in include_fields.iter().enumerate() {
        match include_field {
            Include::Field(_idx, name, kind) => query_fields.push(Field {
                idx: i as u8,
                name: name.clone(),
                kind: kind.clone(),
                ..Default::default()
            }),
            Include::Fields(_idx, field_name, object_name, include_fields, is_list) => {
                if *is_list {
                    query_fields.push(Field {
                        idx: i as u8,
                        name: field_name.clone(),
                        kind: Kind::List {
                            kind: Box::new(Kind::Object {
                                name: object_name.clone(),
                                fields: build_fields_for_query(include_fields),
                            }),
                        },
                        ..Default::default()
                    });
                } else {
                    query_fields.push(Field {
                        idx: i as u8,
                        name: field_name.clone(),
                        kind: Kind::Object {
                            name: object_name.clone(),
                            fields: build_fields_for_query(include_fields),
                        },
                        ..Default::default()
                    });
                }
            }
        }
    }

    query_fields
}
