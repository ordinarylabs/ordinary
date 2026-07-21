// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

pub mod cache;
pub mod exec;
pub mod structure;

use anyhow::bail;
use flexbuffers::VectorReader;
use hashbrown::HashMap;
use ordinary_config::{ContentDefinition, ModelConfig, TemplateRef, TemplateRefField};
use ordinary_storage::RefDepth;
use ordinary_types::{Field, Kind};

#[derive(Clone, Debug)]
pub enum Include {
    /// idx, `field_name`, kind
    Field(u8, String, Kind),
    /// idx, `field_name`, `object_name`, subfields, `is_list`
    Fields(u8, String, String, Vec<Include>, bool),
}

impl Include {
    fn build_for_field(
        field: &Field,
        ref_field: &TemplateRefField,
        model_map: &HashMap<String, ModelConfig>,
        ref_depth: &mut RefDepth,
    ) -> anyhow::Result<Self> {
        let field_idx = field.idx;
        let field_name = field.name.clone();

        match &ref_field.fields {
            Some(nested_ref_fields) => {
                let object_name: String;

                let mut nested = vec![];
                let mut is_list = false;

                let mut nested_field_map = HashMap::new();

                match &field.kind {
                    Kind::List { kind } => {
                        if let Kind::Object { name, fields } = &**kind {
                            object_name = name.clone();

                            for nested_field in fields {
                                nested_field_map.insert(nested_field.name.clone(), nested_field);
                            }

                            is_list = true;
                        } else {
                            bail!("cannot have nested fields on non object");
                        }
                    }
                    Kind::Object { name, fields } => {
                        object_name = name.clone();

                        for nested_field in fields {
                            nested_field_map.insert(nested_field.name.clone(), nested_field);
                        }
                    }
                    Kind::Ref {
                        model,
                        field: _,
                        many: _,
                    } => {
                        object_name = model.clone();

                        if let Some(model) = model_map.get(model) {
                            for nested_field in &model.fields {
                                nested_field_map.insert(nested_field.name.clone(), nested_field);
                            }

                            ref_depth.0.push(((field.idx, 1, None), RefDepth(vec![])));
                        }
                    }
                    _ => bail!("cannot have nested fields on non object"),
                }

                let mut fields_clone = nested_ref_fields.clone();
                fields_clone.sort_by_key(|a| a.idx);

                for nested_ref_field in fields_clone {
                    if let Some(nested_field) = nested_field_map.get(&nested_ref_field.name) {
                        nested.push(Self::build_for_field(
                            nested_field,
                            &nested_ref_field,
                            model_map,
                            ref_depth,
                        )?);
                    }
                }

                nested.shrink_to_fit();
                Ok(Include::Fields(
                    field_idx,
                    field_name,
                    object_name,
                    nested,
                    is_list,
                ))
            }
            None => Ok(Include::Field(field_idx, field_name, field.kind.clone())),
        }
    }

    fn traverse_nested_fields(kind: &Kind) -> Option<Vec<TemplateRefField>> {
        if let Kind::Object { fields, .. } = kind {
            Some(
                fields
                    .iter()
                    .map(|f| TemplateRefField {
                        idx: f.idx,
                        name: f.name.clone(),
                        fields: Self::traverse_nested_fields(&f.kind),
                        ..Default::default()
                    })
                    .collect::<Vec<_>>(),
            )
        } else if let Kind::List { kind } = kind {
            Self::traverse_nested_fields(kind)
        } else {
            None
        }
    }

    pub fn build_for_content(
        content_def: &ContentDefinition,
        template_ref: &TemplateRef,
    ) -> anyhow::Result<Vec<Self>> {
        let mut include_fields = vec![];

        let mut fields_clone = if let Some(fields) = template_ref.fields.clone() {
            fields
        } else {
            content_def
                .fields
                .iter()
                .map(|f| TemplateRefField {
                    idx: f.idx,
                    name: f.name.clone(),
                    fields: Self::traverse_nested_fields(&f.kind),
                    ..Default::default()
                })
                .collect::<Vec<_>>()
        };

        fields_clone.sort_by_key(|a| a.idx);

        let mut content_def_field_map = HashMap::new();
        for field in &content_def.fields {
            content_def_field_map.insert(field.name.clone(), field);
        }

        for field in fields_clone {
            if let Some(def_field) = content_def_field_map.get(&field.name) {
                let include = Self::build_for_field(
                    def_field,
                    &field,
                    &HashMap::new(),
                    &mut RefDepth(vec![]),
                )?;
                include_fields.push(include);
            }
        }

        include_fields.shrink_to_fit();
        Ok(include_fields)
    }

    pub fn build_for_model(
        model_config: &ModelConfig,
        template_ref: &TemplateRef,
        model_map: &HashMap<String, ModelConfig>,
    ) -> anyhow::Result<(Vec<Self>, RefDepth)> {
        let mut include_fields = vec![];

        let mut fields_clone = if let Some(fields) = template_ref.fields.clone() {
            fields
        } else {
            model_config
                .fields
                .iter()
                .map(|f| TemplateRefField {
                    idx: f.idx,
                    name: f.name.clone(),
                    fields: Self::traverse_nested_fields(&f.kind),
                    ..Default::default()
                })
                .collect::<Vec<_>>()
        };

        fields_clone.sort_by_key(|a| a.idx);

        let mut model_config_field_map = HashMap::new();
        for field in &model_config.fields {
            model_config_field_map.insert(field.name.clone(), field);
        }
        let mut ref_depth = RefDepth(vec![]);

        for field in fields_clone {
            if let Some(def_field) = model_config_field_map.get(&field.name) {
                let include = Self::build_for_field(def_field, &field, model_map, &mut ref_depth)?;
                include_fields.push(include);
            }
        }

        include_fields.shrink_to_fit();
        Ok((include_fields, ref_depth))
    }

    pub fn marry(
        &self,
        builder: &mut flexbuffers::VectorBuilder,
        reader: &VectorReader<&[u8]>,
    ) -> anyhow::Result<()> {
        match self {
            Include::Field(idx, _name, kind) => {
                kind.copy_to(&reader.idx(*idx as usize), builder, None)?;
            }
            Include::Fields(idx, _field_name, _object_name, fields, is_list) => {
                let mut nested = builder.start_vector();
                let reader = reader.idx(*idx as usize).as_vector();

                if *is_list {
                    for list_reader in &reader {
                        let mut builder = nested.start_vector();

                        for field in fields {
                            field.marry(&mut builder, &list_reader.as_vector())?;
                        }

                        builder.end_vector();
                    }
                } else {
                    for field in fields {
                        field.marry(&mut nested, &reader)?;
                    }
                }

                nested.end_vector();
            }
        }

        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum QueryKind {
    /// name of query string key
    Param(String),
    /// path position, whether it's a wildcard
    Segment(usize, bool),
    /// token field idx
    Token(u8),
    /// if there is no query
    None,
}

#[derive(Clone, Debug)]
pub enum Query {
    /// model kind, field idx, type
    Model(
        u8,
        u8,
        Kind,
        RefDepth,
        Option<ordinary_storage::QueryExpression>,
    ),
    /// def idx, field idx, type
    Content(u8, u8, Kind),

    /// def idx
    ContentMulti(u8),
}
