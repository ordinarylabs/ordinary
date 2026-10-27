#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

    clippy::missing_errors_doc,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use anyhow::bail;
use bytes::{BufMut, BytesMut};
use flexbuffers::VectorBuilder;
use heck::ToPascalCase;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};
use std::str::FromStr;
use url::Url;
use uuid::Uuid;

/// Struct representation of an item in the `seeds.json`
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct JsonDatabaseItem {
    /// present if already written
    pub uuid: Option<String>,
    /// specifies which content definition the object should
    /// be validated against.
    pub instance_of: String,
    /// fields to be validated and then stored for consumption
    /// by templates.
    pub fields: BTreeMap<String, Value>,
}

/// Fields are used to describe properties on a model,
/// IO for functions/integrations and content definitions.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Field {
    /// The index used for compact, vector based serialization.
    /// The index is preserved even if the property name changes.
    /// Each field must be assigned an index value from 0-255, with
    /// no gaps (i.e. cannot go from 2 to 4 without also having a field
    /// with an index of 3).
    pub idx: u8,
    /// this is the name that is used when accessing a property in a template
    /// and will be the name that is used in the JSON serialized format.
    pub name: String,
    /// the "kind" represents the type of the value that will
    /// be stored or sent.
    pub kind: Kind,
    /// Used for models and content definitions. Determines whether
    /// you can access an object/item by this property. All items
    /// have are automatically stored ID that can be used for look
    /// up if no properties are indexed.
    ///
    /// Note: `indexed` fields also have a uniqueness constraint.
    ///
    /// !! Important: only `String`, `Uuid` and `Url` kinds can be indexed
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub indexed: Option<bool>,
    /// Specifies whether field can be queried via Gte/Gt, Lte/Lt, Eq and `BeginsWith`.
    ///
    /// !! Important: only `Bool`, `String`, `Url`, `Uuid`, `Timestamp`, `U8/16/32/64`, `I8/16/32/64`,
    /// !! and `F32/64` kinds can be made queryable.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub queryable: Option<bool>,
    /// Used for integrations, so that a property on the external
    /// resource's response can be renamed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub mapping: Option<String>,
    /// Optional message to hint to the user
    /// in an editor.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub doc: Option<String>,

    // todo: configure with CompressionAlgorithm
    /// Compresses the value of the field using the Zstd compression algorithm (level 4).
    ///
    /// Note: at some point in the future, compression levels and compression algorithm
    /// selection will be configurable.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub compressed: Option<bool>,

    /// Encrypts the field using `XChaCha20Poly1305`.
    ///
    /// Note: The storage encryption key is stored on the same
    /// server as the data it's encrypting; anyone with full access
    /// to the server. This is mostly useful for protecting
    /// sensitive data in backups (assuming the key isn't stored with the
    /// backup), and can potentially limit exposure in partial-access context
    /// stemming from a misconfiguration or a mistake in a multi-tenant scenario
    /// (i.e. for whatever reason tenant A's database contents is moved to tenant B's
    /// directory, without the keys also being shifted over).
    ///
    /// !! Important: this is not currently intended for storing *any* meaningfully
    /// !! sensitive data (e.g. SSNs, credit card numbers, passwords, encryption keys, etc.)
    /// !! use (or don't) at your own risk.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub encrypted: Option<bool>,
}

impl Default for Field {
    fn default() -> Field {
        Field {
            idx: 0,
            name: "field".into(),
            kind: Kind::Void,
            indexed: None,
            queryable: None,
            doc: None,
            mapping: None,
            compressed: None,
            encrypted: None,
        }
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum TimeUnit {
    Seconds,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EnumOpt {
    pub idx: u8,
    pub name: String,
}

/// Defines the types recognized by this framework.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub enum Kind {
    /// In the case of one-to-many the deletion of the
    /// parent reference causes a cascading delete (i.e if you have a user, chat, message
    /// relationship structure, deletion of the user or the chat automatically
    /// deletes messages owned by either).
    ///
    /// References must always be bidirectionally defined.
    Ref {
        /// name of model you're referencing.
        model: String,
        /// name of the field on the model.
        field: String,

        /// whether you have many of the referenced model.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(default)]
        many: Option<bool>,
    },
    /// null/void/undefined/None
    #[default]
    Void,
    /// boolean/true/false
    Bool,
    /// integers between
    I8,
    /// integers between
    U8,
    /// integers between
    I16,
    /// integers between
    U16,
    /// integers between
    I32,
    /// integers between
    U32,
    /// integers between
    I64,
    /// integers between
    U64,
    /// floats between
    F32,
    /// floats between
    F64,
    /// universal unique identifiers. 16 bytes
    /// or 36 characters.
    Uuid,
    // todo: IpV4,
    // todo: IpV6,
    // todo: Email,
    /// must be a valid URL
    Url,
    /// unix timestamp
    Timestamp {
        unit: TimeUnit,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(default)]
        fmt: Option<String>,
    },
    // todo: Duration,
    /// array of bytes.
    Blob,
    /// text/string/characters.
    String,
    /// JSON formatted string.
    Json,
    // XML formatted string.
    // todo: Xml,
    /// Markdown formatted string
    Markdown,
    /// array of values.
    List {
        /// the type for the values stored in the list.
        #[cfg_attr(feature = "utoipa", schema(no_recursion))]
        kind: Box<Kind>,
    },
    /// Select from a list of options. Stored as its u8 index value.
    Enum { name: String, opts: Vec<EnumOpt> },
    /// complex kind with its own name and subfields.
    Object {
        /// the object definition's name.
        name: String,
        /// nested subfields.
        #[cfg_attr(feature = "utoipa", schema(no_recursion))]
        fields: Vec<Field>,
    },
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ref { .. } => write!(f, "Ref"),
            Self::Void => write!(f, "Void"),
            Self::Bool => write!(f, "Bool"),
            Self::I8 => write!(f, "I8"),
            Self::I16 => write!(f, "I16"),
            Self::I32 => write!(f, "I132"),
            Self::I64 => write!(f, "I164"),
            Self::U8 => write!(f, "U8"),
            Self::U16 => write!(f, "U16"),
            Self::U32 => write!(f, "U32"),
            Self::U64 => write!(f, "U64"),
            Self::F32 => write!(f, "F32"),
            Self::F64 => write!(f, "F64"),
            Self::Uuid => write!(f, "Uuid"),
            Self::Url => write!(f, "Url"),
            Self::Timestamp { unit, .. } => match unit {
                TimeUnit::Seconds => {
                    write!(f, "Timestamp (Seconds)")
                }
            },
            Self::Blob => write!(f, "Blob"),
            Self::String => write!(f, "String"),
            Self::Json => write!(f, "Json"),
            Self::Markdown => write!(f, "Markdown"),
            Self::List { .. } => write!(f, "List"),
            Self::Enum { .. } => write!(f, "Enum"),
            Self::Object { .. } => write!(f, "Object"),
        }
    }
}

impl Kind {
    #[must_use]
    pub fn is_object(&self) -> bool {
        matches!(self, Kind::Object { .. })
    }

    #[must_use]
    pub fn is_list(&self) -> bool {
        matches!(self, Kind::List { .. })
    }

    pub fn sort_sub_fields(&mut self) {
        match self {
            Self::Object { fields, .. } => {
                fields.sort_by_key(|f| f.idx);
                for field in fields {
                    field.kind.sort_sub_fields();
                }
            }
            Self::List { kind } => kind.sort_sub_fields(),
            _ => (),
        }
    }

    #[expect(clippy::too_many_lines)]
    pub fn copy_to(
        &self,
        src: &flexbuffers::Reader<&[u8]>,
        dest: &mut VectorBuilder,
        size: Option<&mut usize>,
    ) -> anyhow::Result<()> {
        match self {
            Self::Ref {
                model: _,
                field: _,
                many,
            } => {
                if many == &Some(true) {
                    let mut ref_ids = dest.start_vector();

                    if let Some(size) = size {
                        for ref_id in &src.as_vector() {
                            *size += ref_id.as_blob().0.len();
                            ref_ids.push(ref_id.as_blob());
                        }
                    } else {
                        for ref_id in &src.as_vector() {
                            ref_ids.push(ref_id.as_blob());
                        }
                    }
                } else {
                    if let Some(size) = size {
                        *size += src.as_blob().0.len();
                    }

                    dest.push(src.as_blob());
                }
            }
            Self::Void => (),
            Self::Bool => {
                if let Some(size) = size {
                    *size += 1;
                }

                let val = src.as_bool();
                dest.push(val);
            }
            Self::I8 => {
                if let Some(size) = size {
                    *size += 1;
                }

                let val = src.as_i8();
                dest.push(val);
            }
            Self::U8 => {
                if let Some(size) = size {
                    *size += 1;
                }

                let val = src.as_u8();
                dest.push(val);
            }
            Self::I16 => {
                if let Some(size) = size {
                    *size += 2;
                }

                let val = src.as_i16();
                dest.push(val);
            }
            Self::U16 => {
                if let Some(size) = size {
                    *size += 2;
                }

                let val = src.as_u16();
                dest.push(val);
            }
            Self::I32 => {
                if let Some(size) = size {
                    *size += 4;
                }

                let val = src.as_i32();
                dest.push(val);
            }
            Self::U32 => {
                if let Some(size) = size {
                    *size += 4;
                }

                let val = src.as_u32();
                dest.push(val);
            }
            Self::I64 => {
                if let Some(size) = size {
                    *size += 8;
                }

                let val = src.as_i64();
                dest.push(val);
            }
            Self::U64 => {
                if let Some(size) = size {
                    *size += 8;
                }

                let val = src.as_u64();
                dest.push(val);
            }
            Self::F32 => {
                if let Some(size) = size {
                    *size += 4;
                }

                let val = src.as_f32();
                dest.push(val);
            }
            Self::F64 => {
                if let Some(size) = size {
                    *size += 8;
                }

                let val = src.as_f64();
                dest.push(val);
            }
            Self::Timestamp { unit, .. } => match unit {
                TimeUnit::Seconds => {
                    if let Some(size) = size {
                        *size += 8;
                    }

                    let val = src.as_i64();
                    dest.push(val);
                }
            },
            Self::Uuid => {
                if let Some(size) = size {
                    *size += 16;
                }

                let uuid = src.as_blob();

                if uuid.0.len() != 16 {
                    bail!("uuid is not len 16");
                }

                dest.push(uuid);
            }
            Self::Blob => {
                if let Some(size) = size {
                    *size += src.as_blob().0.len();
                }

                dest.push(src.as_blob());
            }
            Self::Url => {
                let val = src.as_str();
                if let Some(size) = size {
                    *size += val.len();
                }

                Url::parse(val)?;

                dest.push(val);
            }
            Self::String | Self::Json | Self::Markdown => {
                let val = src.as_str();
                if let Some(size) = size {
                    *size += val.len();
                }

                dest.push(val);
            }
            Self::List { kind } => {
                let mut list = dest.start_vector();

                if let Some(size) = size {
                    for item in &src.as_vector() {
                        kind.copy_to(&item, &mut list, Some(size))?;
                    }
                } else {
                    for item in &src.as_vector() {
                        kind.copy_to(&item, &mut list, None)?;
                    }
                }

                list.end_vector();
            }
            Self::Enum { name: _, opts } => {
                if let Some(size) = size {
                    *size += 1;
                }

                let val = src.as_u8();

                for opt in opts {
                    if val == opt.idx {
                        dest.push(val);
                        break;
                    }
                }
            }
            Self::Object { name: _, fields } => {
                let mut obj = dest.start_vector();
                let src_vec = src.as_vector();

                if let Some(size) = size {
                    for field in fields {
                        let item = src_vec.idx(field.idx as usize);
                        field.kind.copy_to(&item, &mut obj, Some(size))?;
                    }
                } else {
                    for field in fields {
                        let item = src_vec.idx(field.idx as usize);
                        field.kind.copy_to(&item, &mut obj, None)?;
                    }
                }

                obj.end_vector();
            }
        }

        Ok(())
    }

    #[must_use]
    pub fn to_stringified_type(&self, prefix: &str) -> (String, Option<(String, Vec<Field>)>) {
        match self {
            Self::Ref {
                model: _,
                field: _,
                many: _,
            } => {
                // todo
                ("()".to_string(), None)
            }
            Self::Void => ("()".to_string(), None),
            Self::Bool => ("bool".to_string(), None),
            Self::I8 => ("i8".to_string(), None),
            Self::Enum { name: _, opts: _ } | Self::U8 => ("u8".to_string(), None),
            Self::I16 => ("i16".to_string(), None),
            Self::U16 => ("u16".to_string(), None),
            Self::I32 => ("i32".to_string(), None),
            Self::U32 => ("u32".to_string(), None),
            Self::I64 => ("i64".to_string(), None),
            Self::U64 => ("u64".to_string(), None),
            Self::F32 => ("f32".to_string(), None),
            Self::F64 => ("f64".to_string(), None),
            Self::Timestamp { unit, .. } => match unit {
                TimeUnit::Seconds => ("i64".to_string(), None),
            },
            Self::Uuid => ("[u8; 16]".to_string(), None),
            Self::Blob => ("Vec<u8>".to_string(), None),
            Self::String | Self::Json | Self::Markdown | Self::Url => ("String".to_string(), None),
            Self::List { kind } => {
                let (kind, fields) = kind.to_stringified_type(prefix);
                (format!("Vec<{kind}>"), fields)
            }
            Self::Object { name, fields } => {
                let struct_name = format!("{}{}", prefix, name.to_pascal_case());
                (struct_name.clone(), Some((struct_name, fields.clone())))
            }
        }
    }

    #[must_use]
    pub fn to_stringified_type_w_lifetime(
        &self,
        prefix: &str,
        lifetime: &str,
        cow_str: bool,
    ) -> (String, Option<(String, Vec<Field>)>) {
        match self {
            Self::Ref {
                model: _,
                field: _,
                many: _,
            } => {
                // todo
                ("()".to_string(), None)
            }
            Self::Void => ("()".to_string(), None),
            Self::Bool => ("bool".to_string(), None),
            Self::I8 => ("i8".to_string(), None),
            Self::Enum { name: _, opts: _ } | Self::U8 => ("u8".to_string(), None),
            Self::I16 => ("i16".to_string(), None),
            Self::U16 => ("u16".to_string(), None),
            Self::I32 => ("i32".to_string(), None),
            Self::U32 => ("u32".to_string(), None),
            Self::I64 => ("i64".to_string(), None),
            Self::U64 => ("u64".to_string(), None),
            Self::F32 => ("f32".to_string(), None),
            Self::F64 => ("f64".to_string(), None),
            Self::Timestamp { unit, .. } => match unit {
                TimeUnit::Seconds => ("i64".to_string(), None),
            },
            Self::Uuid => ("[u8; 16]".to_string(), None),
            Self::Blob => (format!("&'{lifetime} [u8]"), None),
            Self::String | Self::Json | Self::Markdown | Self::Url => (
                if cow_str {
                    format!("std::borrow::Cow<'{lifetime}, str>")
                } else {
                    format!("&'{lifetime} str")
                },
                None,
            ),
            Self::List { kind } => {
                let (kind, fields) = kind.to_stringified_type_w_lifetime(prefix, lifetime, cow_str);
                (format!("Vec<{kind}>"), fields)
            }
            Self::Object { name, fields } => {
                let struct_name = format!("{}{}", prefix, name.to_pascal_case());
                (struct_name.clone(), Some((struct_name, fields.clone())))
            }
        }
    }

    /// based on <https://docs.rs/flexbuffers/latest/flexbuffers/struct.Reader.html>
    #[must_use]
    pub fn to_flexbuffer_accessor(&self) -> Option<&'static str> {
        match self {
            Self::Ref { .. } | Self::Void | Self::List { .. } | Self::Object { .. } => None,
            Self::Bool => Some(".as_bool()"),
            Self::I8 => Some(".as_i8()"),
            Self::Enum { .. } | Self::U8 => Some(".as_u8()"),
            Self::I16 => Some(".as_i16()"),
            Self::U16 => Some(".as_u16()"),
            Self::I32 => Some(".as_i32()"),
            Self::U32 => Some(".as_u32()"),
            Self::I64 => Some(".as_i64()"),
            Self::U64 => Some(".as_u64()"),
            Self::F32 => Some(".as_f32()"),
            Self::F64 => Some(".as_f64()"),
            Self::Timestamp { unit, .. } => match unit {
                TimeUnit::Seconds => Some(".as_i64()"),
            },
            Self::Uuid => Some(".as_blob().0.try_into().unwrap_or([0u8; 16])"),
            Self::Blob => Some(".as_blob().0"),
            Self::String | Self::Json | Self::Markdown | Self::Url => Some(".as_str()"),
        }
    }

    /// based on <https://component-model.bytecodealliance.org/design/wit.html#primitive-types>
    #[must_use]
    pub fn to_wit_type(&self) -> Option<&'static str> {
        match self {
            // todo: determine best way to support no return type for Void
            // todo: https://component-model.bytecodealliance.org/design/wit.html#built-in-types
            Self::Ref { .. } | Self::List { .. } | Self::Object { .. } => None,
            Self::Void => Some("void"),
            Self::Bool => Some("bool"),
            Self::I8 => Some("s8"),
            // todo: actually use the enum type?
            Self::Enum { .. } | Self::U8 => Some("u8"),
            Self::I16 => Some("s16"),
            Self::U16 => Some("u16"),
            Self::I32 => Some("s32"),
            Self::U32 => Some("u32"),
            Self::I64 => Some("s64"),
            Self::U64 => Some("u64"),
            Self::F32 => Some("f32"),
            Self::F64 => Some("f64"),
            Self::Timestamp { unit, .. } => match unit {
                TimeUnit::Seconds => Some("s64"),
            },
            Self::Uuid | Self::Blob => Some("list<u8>"),
            Self::String | Self::Json | Self::Markdown | Self::Url => Some("string"),
        }
    }
}

#[expect(clippy::too_many_lines)]
/// Validates, converts and pushes a JSON Value to a `FlexBuffer` vector.
pub fn json_to_flexbuffer_vec(
    kind: &Kind,
    value: &Value,
    vec: &mut VectorBuilder<'_>,
) -> anyhow::Result<()> {
    match kind {
        Kind::Void => {
            if let Some(()) = value.as_null() {
                vec.push(());
            } else {
                tracing::warn!("non 'null' value provided for 'Void'");
                vec.push(());
            }
        }
        Kind::Bool => {
            if let Some(bool) = value.as_bool() {
                vec.push(bool);
            } else {
                tracing::warn!("non 'boolean' value provided for 'Bool'");

                match value {
                    Value::Null => vec.push(false),
                    Value::Number(num) => {
                        if let Some(num) = num.as_u64()
                            && num > 0
                        {
                            vec.push(true);
                        } else if let Some(num) = num.as_i64()
                            && num > 0
                        {
                            vec.push(true);
                        } else if let Some(num) = num.as_f64()
                            && num > 0.0
                        {
                            vec.push(true);
                        } else {
                            vec.push(false);
                        }
                    }
                    Value::String(str) => {
                        if str.is_empty() {
                            vec.push(false);
                        } else {
                            vec.push(true);
                        }
                    }
                    Value::Array(arr) => {
                        if arr.is_empty() {
                            vec.push(false);
                        } else if let Some(last) = arr.last() {
                            json_to_flexbuffer_vec(kind, last, vec)?;
                        }
                    }
                    Value::Object(obj) => {
                        if obj.is_empty() {
                            vec.push(false);
                        } else {
                            vec.push(true);
                        }
                    }
                    Value::Bool(_) => unreachable!(),
                }
            }
        }
        Kind::U8 => {
            if let Some(num) = value.as_u64() {
                vec.push(u8::try_from(num)?);
            } else if let Some(str) = value.as_str() {
                let num: u8 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a u8");
            }
        }
        Kind::U16 => {
            if let Some(num) = value.as_u64() {
                vec.push(u16::try_from(num)?);
            } else if let Some(str) = value.as_str() {
                let num: u16 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a u16");
            }
        }
        Kind::U32 => {
            if let Some(num) = value.as_u64() {
                vec.push(u32::try_from(num)?);
            } else if let Some(str) = value.as_str() {
                let num: u32 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a u32");
            }
        }
        Kind::U64 => {
            if let Some(num) = value.as_u64() {
                vec.push(num);
            } else if let Some(str) = value.as_str() {
                let num: u64 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a u64");
            }
        }
        Kind::I8 => {
            if let Some(num) = value.as_i64() {
                vec.push(i8::try_from(num)?);
            } else if let Some(str) = value.as_str() {
                let num: i8 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a i8");
            }
        }
        Kind::I16 => {
            if let Some(num) = value.as_i64() {
                vec.push(i16::try_from(num)?);
            } else if let Some(str) = value.as_str() {
                let num: i16 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a i16");
            }
        }
        Kind::I32 => {
            if let Some(num) = value.as_i64() {
                vec.push(i32::try_from(num)?);
            } else if let Some(str) = value.as_str() {
                let num: i32 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a i32");
            }
        }
        Kind::I64 => {
            if let Some(num) = value.as_i64() {
                vec.push(num);
            } else if let Some(str) = value.as_str() {
                let num: i64 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a i64");
            }
        }
        Kind::F32 => {
            if let Some(num) = value.as_f64() {
                if num <= f32::MAX.into() && num >= f32::MIN.into() {
                    vec.push(num as f32);
                }
            } else if let Some(str) = value.as_str() {
                let num: f32 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a f32");
            }
        }
        Kind::F64 => {
            if let Some(num) = value.as_f64() {
                vec.push(num);
            } else if let Some(str) = value.as_str() {
                let num: f64 = str.parse()?;
                vec.push(num);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a f64");
            }
        }
        Kind::Timestamp { unit, fmt } => {
            match unit {
                TimeUnit::Seconds => {
                    if let Some(_fmt) = fmt {
                        // todo: handle formatted input (string)
                    } else if let Some(num) = value.as_i64() {
                        vec.push(num);
                    } else if let Some(str) = value.as_str() {
                        let num: i64 = str.parse()?;
                        vec.push(num);
                    } else if let Some(arr) = value.as_array()
                        && let Some(last) = arr.last()
                    {
                        json_to_flexbuffer_vec(kind, last, vec)?;
                    } else {
                        bail!("not a i64");
                    }
                }
            }
        }
        Kind::Enum { opts, .. } => {
            if let Some(str) = value.as_str() {
                for opt in opts {
                    if str == opt.name {
                        vec.push(opt.idx);
                        break;
                    }
                }
            } else if let Some(num) = value.as_u64()
                && num < opts.len() as u64
            {
                vec.push(num as u8);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not an 'Enum'")
            }
        }
        Kind::Uuid => {
            if let Some(str) = value.as_str() {
                let uuid = Uuid::from_str(str)?;
                vec.push(flexbuffers::Blob(uuid.as_ref()));
            } else if let Some(arr) = value.as_array() {
                if let Some(last) = arr.last()
                    && let Some(str) = last.as_str()
                {
                    let uuid = Uuid::from_str(str)?;
                    vec.push(flexbuffers::Blob(uuid.as_ref()));
                } else {
                    let mut uuid_bytes = [0u8; 16];

                    for (i, value) in arr.iter().enumerate() {
                        if i < 16
                            && let Some(val) = value.as_u64()
                        {
                            let byte = val as u8;
                            uuid_bytes[i] = byte;
                        }
                    }

                    let uuid = Uuid::from_bytes(uuid_bytes);
                    vec.push(flexbuffers::Blob(uuid.as_ref()));
                }
            } else {
                bail!("not a 'Uuid'")
            }
        }
        Kind::String | Kind::Markdown => {
            if let Some(str) = value.as_str() {
                vec.push(str);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not '{kind}'")
            }
        }
        Kind::Url => {
            if let Some(str) = value.as_str()
                && Url::parse(str).is_ok()
            {
                vec.push(str);
            } else if let Some(arr) = value.as_array()
                && let Some(last) = arr.last()
            {
                json_to_flexbuffer_vec(kind, last, vec)?;
            } else {
                bail!("not a 'Url'")
            }
        }
        Kind::Json => {
            vec.push(value.to_string().as_str());
        }
        Kind::Blob => {
            if let Some(arr) = value.as_array() {
                if let Some(last) = arr.last()
                    && let Some(_str) = last.as_str()
                {
                    // todo: decode string (check for header that indicates format)
                } else {
                    let mut blob = BytesMut::new();

                    for value in arr {
                        if let Some(val) = value.as_u64() {
                            let byte = val as u8;
                            blob.put_u8(byte);
                        }
                    }

                    vec.push(flexbuffers::Blob(blob.as_ref()));
                }
            } else if let Some(_str) = value.as_str() {
                // todo: decode string (check for header that indicates format)
            } else {
                bail!("not a '{kind}'")
            }
        }
        Kind::List { kind } => {
            if let Some(arr) = value.as_array() {
                let mut vec = vec.start_vector();

                for value in arr {
                    json_to_flexbuffer_vec(kind, value, &mut vec)?;
                }

                vec.end_vector();
            } else if let Some(obj) = value.as_object() {
                let mut obj = obj.clone();
                obj.sort_keys();

                let mut vec = vec.start_vector();

                for (_k, value) in &obj {
                    json_to_flexbuffer_vec(kind, value, &mut vec)?;
                }

                vec.end_vector();
            } else {
                bail!("not a {kind}")
            }
        }
        Kind::Object { name, fields } => {
            if let Some(obj) = value.as_object() {
                let mut vec = vec.start_vector();

                for field in fields {
                    if let Some(val) = obj.get(&field.name) {
                        json_to_flexbuffer_vec(&field.kind, val, &mut vec)?;
                    } else {
                        bail!(
                            "field '{}' doesn't exist on JSON for object '{name}'",
                            field.name
                        );
                    }
                }

                vec.end_vector();
            } else if let Some(arr) = value.as_array() {
                let mut vec = vec.start_vector();

                for field in fields {
                    if let Some(val) = arr.get(field.idx as usize) {
                        json_to_flexbuffer_vec(&field.kind, val, &mut vec)?;
                    } else {
                        bail!(
                            "idx '{}' doesn't exist on JSON for array '{name}'",
                            field.idx
                        );
                    }
                }

                vec.end_vector();
            }
        }
        Kind::Ref { .. } => {
            bail!("cannot be of kind 'Ref'");
        }
    }

    Ok(())
}

pub fn flexbuffer_reader_to_string(
    kind: &Kind,
    val: &flexbuffers::Reader<&[u8]>,
) -> anyhow::Result<String> {
    let out = match kind {
        Kind::Ref { .. } | Kind::Void => String::new(),
        Kind::Bool => format!("{}", val.as_bool()),
        Kind::U8 => format!("{}", val.as_u8()),
        Kind::I8 => format!("{}", val.as_i8()),
        Kind::U16 => format!("{}", val.as_u16()),
        Kind::I16 => format!("{}", val.as_i16()),
        Kind::U32 => format!("{}", val.as_u32()),
        Kind::I32 => format!("{}", val.as_i32()),
        Kind::U64 => format!("{}", val.as_u64()),
        Kind::I64 => format!("{}", val.as_i64()),
        Kind::Timestamp { unit, .. } => match unit {
            TimeUnit::Seconds => format!("{}", val.as_i64()),
        },
        Kind::F32 => format!("{}", val.as_f32()),
        Kind::F64 => format!("{}", val.as_f64()),
        Kind::Uuid => Uuid::from_bytes(val.as_blob().0.try_into().unwrap_or([0u8; 16])).to_string(),
        Kind::Blob => Value::Array(
            // todo: b64 encode
            val.as_blob()
                .0
                .iter()
                .map(|v| Value::Number((*v).into()))
                .collect(),
        )
        .to_string(),
        Kind::Url => {
            let val = val.as_str();
            Url::parse(val)?;

            val.into()
        }
        Kind::String | Kind::Markdown | Kind::Json => val.as_str().into(),
        Kind::Enum { name: _, opts } => {
            let opt_idx = val.as_u8();

            for opt in opts {
                if opt.idx == opt_idx {
                    return Ok(opt.name.clone());
                }
            }

            String::new()
        }
        Kind::List { kind } => Value::Array({
            let mut out = vec![];

            for v in &val.as_vector() {
                out.push(flexbuffer_reader_to_json(kind, &v)?);
            }

            out
        })
        .to_string(),
        Kind::Object { name, fields } => {
            let mut fields = fields.clone();
            fields.sort_by_key(|a| a.idx);

            let mut map = serde_json::Map::new();

            let object_vec = val.as_vector();

            let object_vec = if !fields.is_empty() && object_vec.is_empty() {
                let object_blob = val.as_blob().0;
                let object_root = match flexbuffers::Reader::get_root(object_blob) {
                    Ok(root) => root,
                    Err(err) => bail!("{err:?} for object '{name}'"),
                };

                object_root.as_vector()
            } else {
                object_vec
            };

            for (i, v) in object_vec.iter().enumerate() {
                if let Some(field) = fields.get(i) {
                    map.insert(
                        field.name.clone(),
                        flexbuffer_reader_to_json(&field.kind, &v)?,
                    );
                }
            }

            Value::Object(map).to_string()
        }
    };

    Ok(out)
}

pub fn flexbuffer_reader_to_json(
    kind: &Kind,
    val: &flexbuffers::Reader<&[u8]>,
) -> anyhow::Result<Value> {
    let out = match kind {
        Kind::Ref {
            model: _,
            field: _,
            many: _,
        } => {
            // todo
            Value::Null
        }
        Kind::Void => Value::Null,
        Kind::Bool => Value::Bool(val.as_bool()),
        Kind::U8 => Value::Number(val.as_u8().into()),
        Kind::I8 => Value::Number(val.as_i8().into()),
        Kind::U16 => Value::Number(val.as_u16().into()),
        Kind::I16 => Value::Number(val.as_i16().into()),
        Kind::U32 => Value::Number(val.as_u32().into()),
        Kind::I32 => Value::Number(val.as_i32().into()),
        Kind::U64 => Value::Number(val.as_u64().into()),
        Kind::I64 => Value::Number(val.as_i64().into()),
        Kind::Timestamp { unit, .. } => match unit {
            TimeUnit::Seconds => Value::Number(val.as_i64().into()),
        },
        Kind::F32 => Value::Number(
            match serde_json::Number::from_f64(f64::from(val.as_f32())) {
                Some(v) => v,
                None => bail!("not a number"),
            },
        ),
        Kind::F64 => Value::Number(match serde_json::Number::from_f64(val.as_f64()) {
            Some(v) => v,
            None => bail!("not a number"),
        }),
        Kind::Uuid => Value::String(
            Uuid::from_bytes(val.as_blob().0.try_into().unwrap_or([0u8; 16])).to_string(),
        ),
        Kind::Blob => Value::Array(
            val.as_blob()
                .0
                .iter()
                .map(|v| Value::Number((*v).into()))
                .collect(),
        ),
        Kind::Url => {
            let val = val.as_str();
            Url::parse(val)?;

            Value::String(val.into())
        }
        Kind::String | Kind::Markdown => Value::String(val.as_str().into()),
        Kind::Json => match serde_json::from_str(val.as_str()) {
            Ok(val) => val,
            Err(_) => Value::String(val.as_str().into()),
        },
        Kind::Enum { name: _, opts } => {
            let opt_idx = val.as_u8();

            for opt in opts {
                if opt.idx == opt_idx {
                    return Ok(Value::String(opt.name.clone()));
                }
            }

            Value::Null
        }
        Kind::List { kind } => Value::Array({
            let mut out = vec![];

            for v in &val.as_vector() {
                out.push(flexbuffer_reader_to_json(kind, &v)?);
            }

            out
        }),
        Kind::Object { name, fields } => {
            let mut fields = fields.clone();
            fields.sort_by_key(|a| a.idx);

            let mut map = serde_json::Map::new();

            let object_vec = val.as_vector();

            let object_vec = if !fields.is_empty() && object_vec.is_empty() {
                let object_blob = val.as_blob().0;
                let object_root = match flexbuffers::Reader::get_root(object_blob) {
                    Ok(root) => root,
                    Err(err) => bail!("{err:?} for object '{name}'"),
                };

                object_root.as_vector()
            } else {
                object_vec
            };

            for (i, v) in object_vec.iter().enumerate() {
                if let Some(field) = fields.get(i) {
                    map.insert(
                        field.name.clone(),
                        flexbuffer_reader_to_json(&field.kind, &v)?,
                    );
                }
            }

            Value::Object(map)
        }
    };

    Ok(out)
}

pub fn flexbuffer_reader_to_path_component(
    kind: &Kind,
    val: &flexbuffers::Reader<&[u8]>,
) -> anyhow::Result<String> {
    Ok(match kind {
        Kind::Ref {
            model: _,
            field: _,
            many: _,
        } => {
            // todo: implement
            String::new()
        }
        Kind::Void => String::new(),
        Kind::Bool => format!("{}", val.as_bool()),
        Kind::U8 => format!("{}", val.as_u8()),
        Kind::I8 => format!("{}", val.as_i8()),
        Kind::U16 => format!("{}", val.as_u16()),
        Kind::I16 => format!("{}", val.as_i16()),
        Kind::U32 => format!("{}", val.as_u32()),
        Kind::I32 => format!("{}", val.as_i32()),
        Kind::U64 => format!("{}", val.as_u64()),
        Kind::I64 => format!("{}", val.as_i64()),
        Kind::Timestamp { unit, .. } => match unit {
            TimeUnit::Seconds => format!("{}", val.as_i64()),
        },
        Kind::F32 => format!(
            "{}",
            match serde_json::Number::from_f64(f64::from(val.as_f32())) {
                Some(v) => v,
                None => bail!("not a number"),
            }
        ),
        Kind::F64 => format!(
            "{}",
            match serde_json::Number::from_f64(val.as_f64()) {
                Some(v) => v,
                None => bail!("not a number"),
            }
        ),
        Kind::Uuid => Uuid::from_bytes(val.as_blob().0.try_into().unwrap_or([0u8; 16])).to_string(),
        Kind::Blob => "TODO_BASE_64".to_string(),
        Kind::Url => "URI_INVALID_PATH_COMPONENT".to_string(),
        Kind::String | Kind::Markdown => val.as_str().into(),
        Kind::Json => match serde_json::from_str(val.as_str()) {
            Ok(val) => val,
            Err(_) => val.as_str().into(),
        },
        Kind::Enum { name: _, opts } => {
            let opt_idx = val.as_u8();

            for opt in opts {
                if opt.idx == opt_idx {
                    return Ok(opt.name.clone());
                }
            }

            String::new()
        }
        Kind::List { kind: _ } | Kind::Object { name: _, fields: _ } => "todo".to_string(),
    })
}
