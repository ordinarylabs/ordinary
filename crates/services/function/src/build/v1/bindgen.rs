// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::bail;
use askama::Template;
use hashbrown::HashSet;
use heck::{ToKebabCase, ToPascalCase, ToSnakeCase};
use ordinary_build_utils::r#gen::{
    field_to_wit_records, flexbuffer_builder, flexbuffer_to_nested_structs, flexbuffer_to_struct,
};
use ordinary_config::{
    DatabaseModelConfig, FunctionAccessAuthOps, FunctionAccessDatabaseOps,
    FunctionAccessPermission, FunctionConfig, HostExtensionConfig, LanguageToolchain,
    OrdinaryAppConfig,
};
use ordinary_types::{Field, Kind, TimeUnit};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub const HOST_WIT: &str = include_str!("../../runtime/v1/host.wit");
pub const GUEST_CARGO_TOML: &str = include_str!("templates/guest/Freight.toml");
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

#[derive(Clone)]
struct Extension {
    name: String,
    ops: Vec<Op>,
}

impl Extension {
    fn snake_case(&self) -> String {
        self.name.to_snake_case()
    }

    fn io_types(&self) -> String {
        let mut out = String::new();

        for op in &self.ops {
            let _ = writeln!(&mut out, "{}", op.input_wit_records());
            let _ = writeln!(&mut out, "{}", op.output_wit_records());
        }

        out
    }
}

#[derive(Clone)]
struct Op {
    id: u16,
    name: String,
    input: Kind,
    output: Kind,
}

impl Op {
    fn pascal_case(&self) -> String {
        self.name.to_pascal_case()
    }

    fn snake_case(&self) -> String {
        self.name.to_snake_case()
    }

    fn input_wit_records(&self) -> String {
        let mut out = String::new();
        let name = format!("{}-input", self.name).to_kebab_case();

        let input_field = Field {
            name: name.clone(),
            kind: self.input.clone(),
            ..Default::default()
        };

        field_to_wit_records(&mut out, &input_field, Some(&name));

        out
    }

    fn input_flexbuffer_builder(&self) -> String {
        flexbuffer_builder(&self.input, &vec!["input".into()])
    }

    fn input_name(&self) -> String {
        format!("{}-input", self.name).to_kebab_case()
    }

    fn output_wit_records(&self) -> String {
        let mut out = String::new();
        let name = format!("{}-output", self.name).to_kebab_case();

        let output_field = Field {
            name: name.clone(),
            kind: self.output.clone(),
            ..Default::default()
        };

        field_to_wit_records(&mut out, &output_field, Some(&name));

        out
    }

    fn output_from_flexbuffer(&self, prefix: &str) -> String {
        flexbuffer_to_struct(self.output.clone(), prefix, false)
    }

    fn output_is_scalar(&self) -> bool {
        !self.output.is_object() && !self.output.is_list()
    }

    fn output_name(&self) -> String {
        format!("{}-output", self.name).to_kebab_case()
    }
}

#[derive(Template)]
#[template(path = "build.sh")]
struct BuildSh<'a> {
    name: &'a str,
    toolchain: LanguageToolchain,
}

fn def_name(kind: &Kind, fallback: &str) -> String {
    if let Kind::Object { name, .. } = kind {
        name.to_owned()
    } else {
        fallback.to_string()
    }
}

trait WitTemplate {
    fn config(&self) -> OrdinaryAppConfig;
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
    config: OrdinaryAppConfig,

    input: &'a Kind,
    output: &'a Kind,

    can_set_claims: bool,

    gets: Vec<Get>,
    queries: Vec<Query>,
    inserts: Vec<Insert>,
    updates: Vec<Update>,
    deletes: Vec<Delete>,

    extensions: Vec<Extension>,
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
    fn config(&self) -> OrdinaryAppConfig {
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
struct GuestWitTemplate<'a> {
    config: OrdinaryAppConfig,
    input: &'a Kind,
    output: &'a Kind,
}

impl WitTemplate for GuestWitTemplate<'_> {
    fn config(&self) -> OrdinaryAppConfig {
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
    config: OrdinaryAppConfig,
    input: &'a Kind,
    output: &'a Kind,
    extensions: Vec<Extension>,
}

impl WitTemplate for BridgeWitTemplate<'_> {
    fn config(&self) -> OrdinaryAppConfig {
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

#[allow(clippy::struct_excessive_bools)]
#[derive(Template)]
#[template(path = "guest/guest.trs")]
struct GuestRsTemplate<'a> {
    input: &'a Kind,
    output: &'a Kind,
    should_borrow_input: bool,
    should_borrow_output: bool,
}

impl RsTemplate for GuestRsTemplate<'_> {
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
    config: OrdinaryAppConfig,
    input: &'a Kind,
    output: &'a Kind,
    can_set_claims: bool,
    gets: Vec<Get>,
    queries: Vec<Query>,
    inserts: Vec<Insert>,
    updates: Vec<Update>,
    deletes: Vec<Delete>,
    variables: Vec<String>,
    extensions: Vec<Extension>,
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
    config: OrdinaryAppConfig,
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
    app_config: &OrdinaryAppConfig,
    function_config: &FunctionConfig,
    extensions: &BTreeMap<String, HostExtensionConfig>,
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
    let mut template_extensions: Vec<Extension> = vec![];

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

            if let FunctionAccessPermission::Extension { name, ops } = access
                && let Some(host_extension_config) = extensions.get(name)
                && let Some(host_ops) = &host_extension_config.ops
            {
                let ops = ops
                    .iter()
                    .filter_map(|op| {
                        host_ops.get(op).map(|host_op| Op {
                            id: host_op.id,
                            name: op.clone(),
                            input: host_op.input.clone(),
                            output: host_op.output.clone(),
                        })
                    })
                    .collect::<Vec<_>>();

                template_extensions.push(Extension {
                    name: name.clone(),
                    ops,
                });
            }
        }
    }

    let runtime_rs = if let Some(tc) = &function_config.toolchain
        && matches!(tc, LanguageToolchain::Lua)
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

        extensions: template_extensions.clone(),
    }
    .render()?;

    let guest_rs = GuestRsTemplate {
        input: function_config.input_validated(),
        output: function_config.output_validated(),
        should_borrow_input: !matches!(function_config.input_validated(), Kind::Void | Kind::Bool),
        should_borrow_output: !matches!(
            function_config.output_validated(),
            Kind::Void | Kind::Bool
        ),
    }
    .render()?;

    let guest_wit = GuestWitTemplate {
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

        variables: function_config.variables.clone().unwrap_or_default(),

        extensions: template_extensions.clone(),
    }
    .render()?;

    let bridge_wit = BridgeWitTemplate {
        config: app_config.clone(),
        input: function_config.input_validated(),
        output: function_config.output_validated(),

        extensions: template_extensions,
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
