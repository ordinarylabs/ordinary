use crate::{OrdinaryConfig, TemplateConfig, TemplateRef, TemplateRefField};
use anyhow::bail;
use hashbrown::{HashMap, HashSet};
use ordinary_types::{Field, Kind};

struct NestedFields(HashMap<String, Option<NestedFields>>);

#[allow(clippy::too_many_lines)]
pub fn validate(config: &OrdinaryConfig) -> anyhow::Result<()> {
    if let Some(content) = &config.content {
        let mut def_idx = vec![];
        let mut def_names = HashMap::new();

        for content_def in &content.definitions {
            let span =
                tracing::info_span!("content_def", name = %content_def.name, idx = content_def.idx);

            span.in_scope(|| {
                if let Some(idx) = def_names.get(&content_def.name) {
                    tracing::error!(
                            collision = idx,
                            "cannot duplicate names"
                        );
                    bail!(
                            "cannot duplicate content def names '{}' for idx {idx} and {}",
                            content_def.name,
                            content_def.idx
                        );
                }

                def_idx.push(content_def.idx);
                def_names.insert(content_def.name.clone(), content_def.idx);

                let mut field_idx = vec![];
                let mut field_names = HashMap::new();

                for field in &content_def.fields {
                    let span = tracing::info_span!("field", name = %field.name, idx = field.idx);

                    span.in_scope(|| {
                        if let Some(idx) = field_names.get(&field.name) {
                            tracing::error!(
                                collision = idx,
                                name = field.name,
                                "cannot duplicate field names"
                            );
                            bail!(
                                "cannot duplicate content def field names '{}' for idx {idx} and {} on content '{}'",
                                field.name,
                                field.idx,
                                content_def.name
                            );
                        }

                        field_idx.push(field.idx);
                        field_names.insert(field.name.clone(), field.idx);

                        Ok(())
                    })?;
                }

                field_idx.sort_unstable();

                for (i, idx) in field_idx.iter().enumerate() {
                    if i != *idx as usize {
                        tracing::error!("field 'idx' must start at 0 and cannot have gaps");
                        bail!("content def field 'idx' must start at 0 and cannot have gaps");
                    }
                }

                Ok(())
            })?;

            def_idx.sort_unstable();

            for (i, idx) in def_idx.iter().enumerate() {
                if i != *idx as usize {
                    tracing::error!("content def 'idx' must start at 0 and cannot have gaps");
                    bail!("content def 'idx' must start at 0 and cannot have gaps");
                }
            }
        }
    }

    if let Some(templates) = &config.templates {
        for template in templates {
            let span = tracing::info_span!("template", name = %template.name, idx = template.idx);

            span.in_scope(|| {
                if let Some(template_globals) = &template.globals {
                    if let Some(top_globals) = config.globals.as_ref() {
                        let top_globals = top_globals
                            .iter()
                            .map(|g| g.name.clone())
                            .collect::<HashSet<String>>();

                        for template_global in template_globals {
                            if !top_globals.contains(template_global) {
                                tracing::error!(global = template_global, options = ?top_globals, "does not exist");
                                bail!("template: {} ({}) -- global '{template_global}' is not defined on the ordinary.json. valid options are: {top_globals:?}", template.name, template.idx);
                            }
                        }
                    } else {
                        tracing::error!("no globals defined in the ordinary.json");
                        bail!("template: {} ({}) -- no globals defined in the ordinary.json", template.name, template.idx);
                    }
                }

                if let Some(template_content) = &template.content {
                    if let Some(content) = &config.content {

                        let mut content_map: HashMap<String, NestedFields> = HashMap::new();

                        for content_def in &content.definitions {
                            let fields = content_def_field_builder(&content_def.fields);
                            content_map.insert(content_def.name.clone(), fields);
                        }

                        for template_ref in template_content {
                            if let Some(content_fields) = content_map.get(&template_ref.name) {
                                template_ref_field_checker(content_fields, &template_ref.fields, template_ref, template, &[])?;
                            } else {
                                tracing::error!(content_def = %template_ref.name, options = ?content_map.keys(), "does not exist");
                                bail!("template: {} ({}) -- content_def '{}' is not defined on the ordinary.json. valid options are: {:?}", template.name, template.idx, template_ref.name, content_map.keys());
                            }
                        }

                    } else {
                        tracing::error!("no content defined in the ordinary.json");
                        bail!("template: {} ({}) -- no content defined in the ordinary.json", template.name, template.idx);
                    }
                }

                Ok(())
            })?;
        }
    }

    Ok(())
}

fn content_def_field_builder(fields: &Vec<Field>) -> NestedFields {
    let mut map = NestedFields(HashMap::new());

    for field in fields {
        match &field.kind {
            Kind::Object { fields, .. } => map
                .0
                .insert(field.name.clone(), Some(content_def_field_builder(fields))),
            Kind::List { kind } => match &**kind {
                // todo: handle lists of lists
                Kind::Object { fields, .. } => map
                    .0
                    .insert(field.name.clone(), Some(content_def_field_builder(fields))),
                _ => map.0.insert(field.name.clone(), None),
            },
            _ => map.0.insert(field.name.clone(), None),
        };
    }

    map
}

fn template_ref_field_checker(
    content_fields: &NestedFields,
    template_fields: &Vec<TemplateRefField>,
    template_ref: &TemplateRef,
    template: &TemplateConfig,
    field_chain: &[String],
) -> anyhow::Result<()> {
    for template_field in template_fields {
        let mut field_chain = field_chain.to_vec();
        field_chain.push(template_field.name.clone());

        if let Some(nested_fields) = content_fields.0.get(&template_field.name) {
            if let Some(nested_fields) = nested_fields {
                if let Some(template_fields) = &template_field.fields {
                    template_ref_field_checker(
                        nested_fields,
                        template_fields,
                        template_ref,
                        template,
                        &field_chain,
                    )?;
                } else {
                    tracing::error!(field = %field_chain.join("."), content_def = %template_ref.name, options = ?nested_fields.0.keys(), "no nested fields provided");
                    bail!(
                        "template: {} ({}) -- field '{}' does not list any nested fields '{}'. include some of the following: {:?}",
                        template.name,
                        template.idx,
                        field_chain.join("."),
                        template_ref.name,
                        nested_fields.0.keys()
                    );
                }
            } else if !content_fields.0.contains_key(&template_field.name) {
                tracing::error!(field = %field_chain.join("."), content_def = %template_ref.name, options = ?content_fields.0.keys(), "does not exist");
                bail!(
                    "template: {} ({}) -- field '{}' is not defined on the content_def '{}'. valid options are: {:?}",
                    template.name,
                    template.idx,
                    field_chain.join("."),
                    template_ref.name,
                    content_fields.0.keys()
                );
            }
        } else {
            tracing::error!(field = %field_chain.join("."), content_def = %template_ref.name, options = ?content_fields.0.keys(), "does not exist");
            bail!(
                "template: {} ({}) -- field '{}' is not defined on the content_def '{}'. valid options are: {:?}",
                template.name,
                template.idx,
                field_chain.join("."),
                template_ref.name,
                content_fields.0.keys()
            );
        }
    }

    Ok(())
}
