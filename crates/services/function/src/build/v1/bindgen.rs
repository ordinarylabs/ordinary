// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::bail;
use askama::Template;
use hashbrown::HashSet;
use heck::{ToKebabCase, ToPascalCase, ToSnakeCase};
use ordinary_build_utils::r#gen::{field_to_flexbuffer_accessor, field_to_wit_records};
use ordinary_config::{
    DatabaseModelConfig, FunctionAccessAuthOps, FunctionAccessDatabaseOps,
    FunctionAccessPermission, FunctionConfig, FunctionToolchain, OrdinaryConfig,
};
use ordinary_types::{Field, Kind, TimeUnit};
use std::collections::BTreeSet;
use std::fmt::Write;

pub const HOST_WIT: &str = include_str!("../../runtime/v1/host.wit");
pub const HARNESS_CARGO_TOML: &str = include_str!("templates/guest/Freight.toml");
pub const BRIDGE_CARGO_TOML: &str = include_str!("templates/bridge/Freight.toml");
pub const BUILDER_CARGO_TOML: &str = include_str!("templates/builder/Freight.toml");
pub const BUILDER_SRC_MAIN_RS: &str = include_str!("templates/builder/src/main.trs");
pub const RUNTIME_CARGO_TOML: &str = include_str!("templates/runtime/Freight.toml");

#[derive(Clone)]
struct Get {
    model: String,
    field: String,
    index_kind: String,
    model_kind: String,
    model_idx: u8,
    field_idx: u8,
    to_bytes_transform: String,
    dont_borrow_field: bool,
}

#[derive(Clone)]
struct Query {
    model: String,
    field: String,
    #[allow(clippy::struct_field_names)]
    query_kind: String,
    model_kind: String,
    model_idx: u8,
    field_idx: u8,
    to_bytes_transform: String,
    dont_borrow_field: bool,
}

#[derive(Clone)]
struct Insert {
    model: String,
    model_idx: u8,
    model_kind: String,
}

#[derive(Clone)]
struct Update {
    model: String,
    model_idx: u8,
    model_kind: String,
}

#[derive(Clone)]
struct Delete {
    model: String,
    model_idx: u8,
}

#[derive(Template)]
#[template(path = "build.sh")]
struct BuildSh<'a> {
    name: &'a str,
    toolchain: FunctionToolchain,
}

fn def_name(kind: &Kind, fallback: &str) -> String {
    if let Kind::Object { name, .. } = kind {
        name.to_owned()
    } else {
        fallback.to_string()
    }
}

trait WitTemplate {
    fn config(&self) -> OrdinaryConfig;
    fn input(&self) -> Kind;
    fn output(&self) -> Kind;

    fn record_claims_defs(&self) -> String {
        let mut out = String::new();

        if let Some(auth) = self.config().auth {
            let fields = auth.access_token.claims;

            let input_field = Field {
                name: "inner_claims".to_string(),
                kind: Kind::Object {
                    name: "inner_claims".into(),
                    fields,
                },
                ..Default::default()
            };

            field_to_wit_records(&mut out, &input_field, Some("claims"));
        } else {
            let _ = writeln!(out, "type %claims = void;");
        }

        out
    }

    fn record_input_defs(&self) -> String {
        let mut out = String::new();

        let input_field = Field {
            name: "input".to_string(),
            kind: self.input(),
            ..Default::default()
        };

        field_to_wit_records(&mut out, &input_field, Some("input"));

        out
    }

    fn input_def_name(&self) -> String {
        def_name(&self.input(), "input").to_kebab_case()
    }

    fn record_output_defs(&self) -> String {
        let mut out = String::new();

        let output_field = Field {
            name: "output".to_string(),
            kind: self.output(),
            ..Default::default()
        };

        field_to_wit_records(&mut out, &output_field, Some("output"));

        out
    }

    fn output_def_name(&self) -> String {
        def_name(&self.output(), "output").to_kebab_case()
    }
}

#[derive(Template)]
#[template(path = "function.wit")]
struct FunctionWitTemplate<'a> {
    config: OrdinaryConfig,

    input: &'a Kind,
    output: &'a Kind,

    can_set_claims: bool,

    gets: Vec<Get>,
    queries: Vec<Query>,
    inserts: Vec<Insert>,
    updates: Vec<Update>,
    deletes: Vec<Delete>,
}

impl FunctionWitTemplate<'_> {
    fn database_model_types(&self) -> String {
        let mut out = String::new();
        let mut model_names = HashSet::new();

        for get in &self.gets {
            model_names.insert(get.model.clone());
        }

        for query in &self.queries {
            model_names.insert(query.model.clone());
        }

        for insert in &self.inserts {
            model_names.insert(insert.model.clone());
        }

        for update in &self.updates {
            model_names.insert(update.model.clone());
        }

        for delete in &self.deletes {
            model_names.insert(delete.model.clone());
        }

        if let Some(database) = &self.config.database {
            for model in &database.models {
                if model_names.contains(&model.name.to_snake_case()) {
                    let model_field = Field {
                        name: model.name.to_kebab_case(),
                        kind: Kind::Object {
                            name: model.name.to_kebab_case(),
                            fields: model.fields.clone(),
                        },
                        ..Default::default()
                    };

                    field_to_wit_records(&mut out, &model_field, None);
                }
            }
        }

        out
    }
}

impl WitTemplate for FunctionWitTemplate<'_> {
    fn config(&self) -> OrdinaryConfig {
        self.config.clone()
    }
    fn input(&self) -> Kind {
        self.input.clone()
    }

    fn output(&self) -> Kind {
        self.output.clone()
    }
}

#[derive(Template)]
#[template(path = "guest.wit")]
struct HarnessWitTemplate<'a> {
    config: OrdinaryConfig,
    input: &'a Kind,
    output: &'a Kind,
}

impl WitTemplate for HarnessWitTemplate<'_> {
    fn config(&self) -> OrdinaryConfig {
        self.config.clone()
    }
    fn input(&self) -> Kind {
        self.input.clone()
    }

    fn output(&self) -> Kind {
        self.output.clone()
    }
}

#[derive(Template)]
#[template(path = "bridge.wit")]
struct BridgeWitTemplate<'a> {
    config: OrdinaryConfig,
    input: &'a Kind,
    output: &'a Kind,
}

impl WitTemplate for BridgeWitTemplate<'_> {
    fn config(&self) -> OrdinaryConfig {
        self.config.clone()
    }
    fn input(&self) -> Kind {
        self.input.clone()
    }

    fn output(&self) -> Kind {
        self.output.clone()
    }
}

trait RsTemplate {
    fn input(&self) -> Kind;
    fn output(&self) -> Kind;

    fn input_struct_name(&self) -> String {
        def_name(&self.input(), "input").to_pascal_case()
    }

    fn input_field_structs(&self) -> (String, Vec<String>) {
        flexbuffer_to_nested_structs(&self.input())
    }

    fn input_struct(&self) -> String {
        flexbuffer_to_struct(self.input(), "", false)
    }

    fn output_struct_name(&self) -> String {
        def_name(&self.output(), "output").to_pascal_case()
    }

    fn output_flexbuffer_builder(&self) -> String {
        flexbuffer_builder(&self.output(), &vec!["output".into()])
    }
}

fn flexbuffer_to_nested_structs(kind: &Kind) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut struct_names = vec![];

    if let Kind::Object { fields, .. } = &kind {
        let _ = writeln!(out, "    let args_vec = args.as_vector();");

        for field in fields {
            if let Kind::Object { name, fields, .. } = &field.kind {
                let struct_name = name.to_pascal_case();
                struct_names.push(struct_name.clone());

                let current_vec = format!("{}_vec", field.name.to_snake_case());
                let _ = writeln!(
                    out,
                    "    let {current_vec} = args_vec.idx({}).as_vector();",
                    field.idx
                );

                let _ = writeln!(
                    out,
                    "    let {} = {struct_name} {{",
                    field.name.to_snake_case(),
                );

                for field in fields {
                    field_to_flexbuffer_accessor(field, &current_vec, &mut out, &mut struct_names);
                }

                let _ = writeln!(out, "    }};");
            } else if let Kind::List { kind: _ } = kind {
                todo!("handle list of objects")
            }
        }
    } else if let Kind::List { kind: _ } = kind {
        todo!("handle list of objects")
    }

    (out, struct_names)
}

fn flexbuffer_to_struct(kind: Kind, type_prefix: &str, uuid_tuple: bool) -> String {
    let mut out = String::new();

    if let Kind::Object { fields, name } = kind {
        let _ = writeln!(out, "{type_prefix}{} {{", name.to_pascal_case());

        for field in fields {
            if let Kind::Object { .. } = field.kind {
                let _ = writeln!(out, "        {},", field.name.to_snake_case());
            } else if let Some(accessor) = field.kind.to_flexbuffer_accessor() {
                let _ = writeln!(
                    out,
                    "        {}: args_vec.idx({}){}.into(),",
                    field.name.to_snake_case(),
                    field.idx,
                    accessor
                );
            }
        }

        let _ = writeln!(out, "}}");
    } else if let Kind::List { kind } = kind {
        let _ = writeln!(out, "args_vec.iter().map(|args| {{");
        let _ = writeln!(out, "let args_vec = args.as_vector();");
        if uuid_tuple {
            let _ = writeln!(out, "(args_vec.idx(0).as_blob().0.to_vec(),");
        }
        let _ = writeln!(out, "{}", flexbuffer_to_struct(*kind, type_prefix, false));
        if uuid_tuple {
            let _ = writeln!(out, ")");
        }
        let _ = writeln!(out, "}}).collect::<Vec<_>>()");
    } else if let Some(accessor) = kind.to_flexbuffer_accessor() {
        let _ = writeln!(out, "args{accessor}.into()");
    } else if let Kind::Void = kind {
        let _ = writeln!(out, "ordinary::guest::types::Void::Void");
    }

    out
}

fn flexbuffer_object_builder(
    out: &mut String,
    mut fields: Vec<Field>,
    name: &str,
    parent: &str,
    nest_chain: &Vec<String>,
) {
    fields.sort_by_key(|f| f.idx);

    let object_name = name.to_snake_case();
    let object_vec = format!("{object_name}_vec");

    let mut chain = String::new();

    for nest in nest_chain {
        let _ = write!(chain, "{nest}.");
    }

    let _ = writeln!(out, "let mut {object_vec} = {parent}.start_vector();\n");

    for field in fields {
        let field_name = field.name.to_snake_case();

        let mut nest_chain = nest_chain.clone();
        nest_chain.push(field_name.clone());

        match &field.kind {
            Kind::Object { fields, name } => {
                flexbuffer_object_builder(out, fields.clone(), name, &object_vec, &nest_chain);
            }
            Kind::List { kind } => {
                flexbuffer_list_builder(out, kind, &field_name, &object_vec, &nest_chain);
            }
            Kind::String | Kind::Json | Kind::Markdown | Kind::Url => {
                let _ = writeln!(out, "{object_vec}.push({chain}{field_name}.as_str());");
            }
            Kind::Uuid | Kind::Blob => {
                let _ = writeln!(
                    out,
                    "{object_vec}.push(flexbuffers::Blob({chain}{field_name}.as_ref()));"
                );
            }
            Kind::Ref { .. } | Kind::Void => {
                let _ = writeln!(out, "{object_vec}.push(());");
            }
            _ => {
                let _ = writeln!(out, "{object_vec}.push({chain}{field_name});");
            }
        }
    }

    let _ = writeln!(out, "{object_vec}.end_vector();");
}

fn flexbuffer_list_builder(
    out: &mut String,
    kind: &Kind,
    name: &str,
    parent: &str,
    nest_chain: &Vec<String>,
) {
    let list_name = name.to_snake_case();
    let list_vec = format!("{list_name}_vec");

    let mut chain = String::new();

    for nest in nest_chain {
        let _ = write!(chain, "{nest}.");
    }

    chain.pop();

    let _ = writeln!(out, "let mut {list_vec} = {parent}.start_vector();\n");
    let _ = writeln!(out, "for item in {chain}.iter() {{");

    match kind {
        Kind::Object { fields, name } => {
            flexbuffer_object_builder(out, fields.clone(), name, &list_vec, &vec!["item".into()]);
        }
        Kind::List { kind } => {
            flexbuffer_list_builder(
                out,
                kind,
                &format!("{list_name}_list"),
                &list_vec,
                &vec!["item".into()],
            );
        }
        Kind::String | Kind::Json | Kind::Markdown | Kind::Url => {
            let _ = writeln!(out, "{list_vec}.push(item.as_str());");
        }
        Kind::Uuid | Kind::Blob => {
            let _ = writeln!(out, "{list_vec}.push(flexbuffers::Blob(item.as_ref()));");
        }
        Kind::Ref { .. } | Kind::Void => {
            let _ = writeln!(out, "{list_vec}.push(());");
        }
        _ => {
            let _ = writeln!(out, "{list_vec}.push(*item);");
        }
    }

    let _ = writeln!(out, "}}\n{list_vec}.end_vector();");
}

fn flexbuffer_builder(kind: &Kind, nest_chain: &Vec<String>) -> String {
    let mut out = String::new();

    match kind {
        Kind::Object { fields, name } => {
            flexbuffer_object_builder(&mut out, fields.clone(), name, "builder", nest_chain);
        }
        Kind::List { kind } => {
            flexbuffer_list_builder(&mut out, kind, "list", "builder", &vec!["output".into()]);
        }
        Kind::String | Kind::Json | Kind::Markdown | Kind::Url => {
            let _ = writeln!(out, "builder.build_singleton(output.as_str());");
        }
        Kind::Uuid | Kind::Blob => {
            let _ = writeln!(
                out,
                "builder.build_singleton(flexbuffers::Blob(output.as_ref()));"
            );
        }
        Kind::Ref { .. } | Kind::Void => {
            let _ = writeln!(out, "builder.build_singleton(());");
        }
        _ => {
            let _ = writeln!(out, "builder.build_singleton(*output);");
        }
    }

    out
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Template)]
#[template(path = "guest/guest.trs")]
struct HarnessRsTemplate<'a> {
    input: &'a Kind,
    output: &'a Kind,
    should_borrow_input: bool,
    should_borrow_output: bool,
}

impl RsTemplate for HarnessRsTemplate<'_> {
    fn input(&self) -> Kind {
        self.input.clone()
    }

    fn output(&self) -> Kind {
        self.output.clone()
    }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Template)]
#[template(path = "bridge/bridge.trs")]
struct BridgeRsTemplate<'a> {
    config: OrdinaryConfig,
    input: &'a Kind,
    output: &'a Kind,
    can_set_claims: bool,
    gets: Vec<Get>,
    queries: Vec<Query>,
    inserts: Vec<Insert>,
    updates: Vec<Update>,
    deletes: Vec<Delete>,
}

impl BridgeRsTemplate<'_> {
    fn single_database_model_to_struct_out(&self, model: &str) -> String {
        if let Some(database) = &self.config.database
            && let Some(model_config) = database.models.iter().find(|mc| mc.name == model)
        {
            flexbuffer_to_struct(
                Kind::Object {
                    name: model_config.name.to_pascal_case(),
                    fields: model_config.fields.clone(),
                },
                "exports::ordinary::function::database::",
                false,
            )
        } else {
            String::new()
        }
    }

    fn multi_database_model_to_struct_out(&self, model: &str) -> String {
        if let Some(database) = &self.config.database
            && let Some(model_config) = database.models.iter().find(|mc| mc.name == model)
        {
            flexbuffer_to_struct(
                Kind::List {
                    kind: Box::new(Kind::Object {
                        name: model_config.name.to_pascal_case(),
                        fields: model_config.fields.clone(),
                    }),
                },
                "exports::ordinary::function::database::",
                true,
            )
        } else {
            String::new()
        }
    }

    fn upsert_flexbuffer_builder(&self, model: &str) -> String {
        if let Some(database) = &self.config.database
            && let Some(model_config) = database.models.iter().find(|mc| mc.name == model)
        {
            let fields = model_config
                .fields
                .clone()
                .iter()
                .map(|f| Field {
                    idx: f.idx - 1,
                    ..f.to_owned()
                })
                .collect::<Vec<_>>();

            let kind = Kind::Object {
                name: model_config.name.to_pascal_case(),
                fields,
            };

            flexbuffer_builder(&kind, &vec!["item".into()])
        } else {
            String::new()
        }
    }

    fn claims_flexbuffer_builder(&self) -> String {
        if let Some(auth) = &self.config.auth {
            let mut fields = vec![Field {
                idx: 0,
                name: "account".into(),
                kind: Kind::String,
                ..Default::default()
            }];
            fields.extend_from_slice(&auth.access_token.claims[..]);

            let kind = Kind::Object {
                name: "claims".to_pascal_case(),
                fields,
            };

            flexbuffer_builder(&kind, &vec!["claims".into()])
        } else {
            "let builder_vec = builder.start_vector(); builder_vec.end_vector();".into()
        }
    }
}

impl RsTemplate for BridgeRsTemplate<'_> {
    fn input(&self) -> Kind {
        self.input.clone()
    }

    fn output(&self) -> Kind {
        self.output.clone()
    }
}

#[derive(Template)]
#[template(path = "runtime/src/lib.trs")]
struct RuntimeSrcLibRs<'a> {
    config: OrdinaryConfig,
    input: &'a Kind,
    output: &'a Kind,
    can_set_claims: bool,
    gets: Vec<Get>,
    queries: Vec<Query>,
    inserts: Vec<Insert>,
    updates: Vec<Update>,
    deletes: Vec<Delete>,
}

impl RuntimeSrcLibRs<'_> {
    fn additional_type_attrs(&self) -> String {
        let mut out = String::new();
        let mut input_output_set = BTreeSet::new();
        let mut claims_set = BTreeSet::new();
        let mut model_set = BTreeSet::new();

        Self::traverse_object_names(self.input, &mut input_output_set);
        Self::traverse_object_names(self.output, &mut input_output_set);

        if let Some(auth) = &self.config.auth {
            for field in &auth.access_token.claims {
                Self::traverse_object_names(&field.kind, &mut claims_set);
            }
        }

        for get in &self.gets {
            model_set.insert(get.model.clone());
        }

        for query in &self.queries {
            model_set.insert(query.model.clone());
        }

        for insert in &self.inserts {
            model_set.insert(insert.model.clone());
        }

        for update in &self.updates {
            model_set.insert(update.model.clone());
        }

        for delete in &self.deletes {
            model_set.insert(delete.model.clone());
        }

        for name in input_output_set {
            let name = name.to_kebab_case();
            let _ = writeln!(
                out,
                r#""ordinary:guest/types@1.0.0/{name}": [#[derive(serde::Serialize, serde::Deserialize)]],"#
            );
        }

        for name in claims_set {
            let name = name.to_kebab_case();
            let _ = writeln!(
                out,
                r#""ordinary:guest/types@1.0.0/{name}": [#[derive(serde::Serialize, serde::Deserialize)]],"#
            );
        }

        for model in model_set {
            let name = model.to_kebab_case();
            let _ = writeln!(
                out,
                r#""ordinary:function/database@1.0.0/{name}": [#[derive(serde::Serialize, serde::Deserialize)]],"#
            );
        }

        out
    }

    fn traverse_object_names(kind: &Kind, set: &mut BTreeSet<String>) {
        match kind {
            Kind::List { kind } => {
                Self::traverse_object_names(kind, set);
            }
            Kind::Object { name, fields } => {
                set.insert(name.clone());

                for field in fields {
                    Self::traverse_object_names(&field.kind, set);
                }
            }
            _ => (),
        }
    }
}

pub struct RustBindgenResult {
    pub function_wit: String,
    pub guest_rs: String,
    pub guest_wit: String,
    pub bridge_rs: String,
    pub bridge_wit: String,
    pub build_sh: String,
    pub runtime_rs: Option<String>,
}

#[allow(clippy::too_many_lines)]
pub fn bindgen(
    app_config: &OrdinaryConfig,
    function_config: &FunctionConfig,
) -> anyhow::Result<RustBindgenResult> {
    let build_sh = BuildSh {
        name: function_config.name_validated(),
        toolchain: function_config.toolchain.clone().unwrap_or_default(),
    }
    .render()?;

    let mut can_set_claims = false;

    let mut rs_gets = vec![];
    let mut rs_queries = vec![];
    let mut rs_inserts = vec![];
    let mut rs_updates = vec![];
    let mut rs_deletes = vec![];

    let mut wit_gets = vec![];
    let mut wit_queries = vec![];
    let mut wit_inserts = vec![];
    let mut wit_updates = vec![];
    let mut wit_deletes = vec![];

    if let Some(access) = &function_config.access {
        for access in access {
            if let FunctionAccessPermission::Database { model: name, ops } = access
                && let Some(database) = &app_config.database
                && let Some(model_config) = database.models.iter().find(|mc| mc.name == *name)
            {
                for op in ops {
                    match op {
                        FunctionAccessDatabaseOps::Get => {
                            push_gets(
                                &mut rs_gets,
                                &mut wit_gets,
                                name,
                                model_config,
                                &Field {
                                    idx: 0,
                                    name: "id".into(),
                                    kind: Kind::Uuid,
                                    ..Default::default()
                                },
                            )?;

                            for field in &model_config.fields {
                                if field.indexed == Some(true) {
                                    push_gets(
                                        &mut rs_gets,
                                        &mut wit_gets,
                                        name,
                                        model_config,
                                        field,
                                    )?;
                                }
                            }
                        }
                        FunctionAccessDatabaseOps::Query => {
                            for field in &model_config.fields {
                                if field.queryable == Some(true) {
                                    push_queries(
                                        &mut rs_queries,
                                        &mut wit_queries,
                                        name,
                                        model_config,
                                        field,
                                    )?;
                                }
                            }
                        }
                        FunctionAccessDatabaseOps::Insert => {
                            push_inserts(&mut rs_inserts, &mut wit_inserts, name, model_config);
                        }
                        FunctionAccessDatabaseOps::Update => {
                            push_updates(&mut rs_updates, &mut wit_updates, name, model_config);
                        }
                        FunctionAccessDatabaseOps::Delete => {
                            push_deletes(&mut rs_deletes, &mut wit_deletes, name, model_config);
                        }
                    }
                }
            }

            if let FunctionAccessPermission::Auth { ops } = access {
                for op in ops {
                    match op {
                        FunctionAccessAuthOps::SetClaims => {
                            can_set_claims = true;
                        }
                    }
                }
            }
        }
    }

    let runtime_rs = if let Some(tc) = &function_config.toolchain
        && matches!(tc, FunctionToolchain::Lua)
    {
        Some(
            RuntimeSrcLibRs {
                config: app_config.clone(),

                input: function_config.input_validated(),
                output: function_config.output_validated(),

                can_set_claims,

                gets: rs_gets.clone(),
                queries: rs_queries.clone(),
                inserts: rs_inserts.clone(),
                updates: rs_updates.clone(),
                deletes: rs_deletes.clone(),
            }
            .render()?,
        )
    } else {
        None
    };

    let function_wit = FunctionWitTemplate {
        config: app_config.clone(),

        input: function_config.input_validated(),
        output: function_config.output_validated(),

        can_set_claims,

        gets: wit_gets,
        queries: wit_queries,
        inserts: wit_inserts,
        updates: wit_updates,
        deletes: wit_deletes,
    }
    .render()?;

    let guest_rs = HarnessRsTemplate {
        input: function_config.input_validated(),
        output: function_config.output_validated(),
        should_borrow_input: !matches!(function_config.input_validated(), Kind::Void | Kind::Bool),
        should_borrow_output: !matches!(
            function_config.output_validated(),
            Kind::Void | Kind::Bool
        ),
    }
    .render()?;

    let guest_wit = HarnessWitTemplate {
        config: app_config.clone(),
        input: function_config.input_validated(),
        output: function_config.output_validated(),
    }
    .render()?;

    let bridge_rs = BridgeRsTemplate {
        config: app_config.clone(),

        input: function_config.input_validated(),
        output: function_config.output_validated(),

        can_set_claims,

        gets: rs_gets,
        queries: rs_queries,
        inserts: rs_inserts,
        updates: rs_updates,
        deletes: rs_deletes,
    }
    .render()?;

    let bridge_wit = BridgeWitTemplate {
        config: app_config.clone(),
        input: function_config.input_validated(),
        output: function_config.output_validated(),
    }
    .render()?;

    Ok(RustBindgenResult {
        function_wit,
        guest_rs,
        guest_wit,
        bridge_rs,
        bridge_wit,
        build_sh,
        runtime_rs,
    })
}

fn push_gets(
    rs_gets: &mut Vec<Get>,
    wit_gets: &mut Vec<Get>,
    model_name: &str,
    model_config: &DatabaseModelConfig,
    field: &Field,
) -> anyhow::Result<()> {
    let dont_borrow_field = matches!(
        field.kind,
        Kind::U8
            | Kind::U16
            | Kind::U32
            | Kind::U64
            | Kind::I8
            | Kind::I16
            | Kind::I32
            | Kind::I64
            | Kind::Timestamp { .. }
    );

    let (mut rs_index_kind, _) = field.kind.to_stringified_type("");
    let Some(wit_index_kind) = field.kind.to_wit_type() else {
        bail!("no wit type for kind");
    };

    if rs_index_kind == "[u8; 16]" {
        rs_index_kind = "Vec<u8>".into();
    }

    let to_bytes_transform = get_to_bytes_transform(field);

    rs_gets.push(Get {
        model: model_name.to_snake_case(),
        field: field.name.to_snake_case(),
        index_kind: rs_index_kind,
        model_kind: model_name.to_pascal_case(),
        field_idx: field.idx,
        model_idx: model_config.idx,
        to_bytes_transform: to_bytes_transform.into(),
        dont_borrow_field,
    });

    wit_gets.push(Get {
        model: model_name.to_kebab_case(),
        field: field.name.to_kebab_case(),
        index_kind: wit_index_kind.into(),
        model_kind: model_name.to_kebab_case(),
        field_idx: field.idx,
        model_idx: model_config.idx,
        to_bytes_transform: to_bytes_transform.into(),
        dont_borrow_field,
    });

    Ok(())
}

fn push_queries(
    rs_queries: &mut Vec<Query>,
    wit_queries: &mut Vec<Query>,
    model_name: &str,
    model_config: &DatabaseModelConfig,
    field: &Field,
) -> anyhow::Result<()> {
    let dont_borrow_field = matches!(
        field.kind,
        Kind::U8
            | Kind::U16
            | Kind::U32
            | Kind::U64
            | Kind::I8
            | Kind::I16
            | Kind::I32
            | Kind::I64
            | Kind::Timestamp { .. }
    );

    let (mut rs_index_kind, _) = field.kind.to_stringified_type("");
    let Some(wit_index_kind) = field.kind.to_wit_type() else {
        bail!("no wit type for kind");
    };

    if rs_index_kind == "[u8; 16]" {
        rs_index_kind = "Vec<u8>".into();
    }

    let to_bytes_transform = get_to_bytes_transform(field);

    rs_queries.push(Query {
        model: model_name.to_snake_case(),
        field: field.name.to_snake_case(),
        query_kind: rs_index_kind,
        model_kind: model_name.to_pascal_case(),
        field_idx: field.idx,
        model_idx: model_config.idx,
        to_bytes_transform: to_bytes_transform.into(),
        dont_borrow_field,
    });

    wit_queries.push(Query {
        model: model_name.to_kebab_case(),
        field: field.name.to_kebab_case(),
        query_kind: wit_index_kind.into(),
        model_kind: model_name.to_kebab_case(),
        field_idx: field.idx,
        model_idx: model_config.idx,
        to_bytes_transform: to_bytes_transform.into(),
        dont_borrow_field,
    });

    Ok(())
}

fn push_inserts(
    rs_inserts: &mut Vec<Insert>,
    wit_inserts: &mut Vec<Insert>,
    model_name: &str,
    model_config: &DatabaseModelConfig,
) {
    rs_inserts.push(Insert {
        model: model_name.to_snake_case(),
        model_idx: model_config.idx,
        model_kind: model_name.to_pascal_case(),
    });

    wit_inserts.push(Insert {
        model: model_name.to_kebab_case(),
        model_idx: model_config.idx,
        model_kind: model_name.to_kebab_case(),
    });
}

fn push_updates(
    rs_updates: &mut Vec<Update>,
    wit_updates: &mut Vec<Update>,
    model_name: &str,
    model_config: &DatabaseModelConfig,
) {
    rs_updates.push(Update {
        model: model_name.to_snake_case(),
        model_idx: model_config.idx,
        model_kind: model_name.to_pascal_case(),
    });

    wit_updates.push(Update {
        model: model_name.to_kebab_case(),
        model_idx: model_config.idx,
        model_kind: model_name.to_kebab_case(),
    });
}

fn push_deletes(
    rs_deletes: &mut Vec<Delete>,
    wit_deletes: &mut Vec<Delete>,
    model_name: &str,
    model_config: &DatabaseModelConfig,
) {
    rs_deletes.push(Delete {
        model: model_name.to_snake_case(),
        model_idx: model_config.idx,
    });

    wit_deletes.push(Delete {
        model: model_name.to_kebab_case(),
        model_idx: model_config.idx,
    });
}

fn get_to_bytes_transform(field: &Field) -> &str {
    match &field.kind {
        Kind::Uuid | Kind::Blob => ".as_ref()",
        Kind::Timestamp { unit, .. } => match &unit {
            TimeUnit::Seconds => ".to_be_bytes().as_ref()",
        },
        Kind::U8
        | Kind::U16
        | Kind::U32
        | Kind::U64
        | Kind::I8
        | Kind::I16
        | Kind::I32
        | Kind::I64
        | Kind::F32
        | Kind::F64 => ".to_be_bytes().as_ref()",
        _ => ".as_bytes()",
    }
}
