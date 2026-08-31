// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::tracing::StrString;
use serde::ser::SerializeMap;
use smallvec::SmallVec;
use std::fmt;
use std::fmt::Debug;
use tracing_core::Field;
use tracing_core::field::Visit;

pub struct DomainVisitor(pub Option<String>);

impl Visit for DomainVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "domain" {
            self.0 = Some(value.to_owned());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "domain" {
            self.0 = Some(format!("{value:?}"));
        }
    }
}

pub struct HostVisitor(pub Option<String>);

impl Visit for HostVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "host" {
            self.0 = Some(value.to_owned());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "host" {
            self.0 = Some(format!("{value:?}"));
        }
    }
}

pub struct SniVisitor(pub Option<String>);

impl Visit for SniVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "sni" {
            self.0 = Some(value.to_owned());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "sni" {
            self.0 = Some(format!("{value:?}"));
        }
    }
}

#[derive(Clone)]
pub struct JsonVisitor<'a> {
    i: Option<usize>,
    pub name: Option<String>,
    values: SmallVec<[(StrString<'a>, serde_json::Value); 9]>,
}

impl<'a> JsonVisitor<'a> {
    pub fn new(initial: Option<SmallVec<[(StrString<'a>, serde_json::Value); 9]>>) -> Self {
        Self {
            i: None,
            name: None,
            values: initial.unwrap_or_default(),
        }
    }

    pub fn set_i(&mut self, i: usize) {
        self.i = Some(i);
    }

    pub fn set_name(&mut self, name: String) {
        self.name = Some(name);
    }
}

impl serde::Serialize for JsonVisitor<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut serializer = serializer.serialize_map(Some(self.values.len() + 1))?;

        // if span
        if let Some(i) = &self.i {
            serializer.serialize_entry("_", i)?;

            for (key, value) in &self.values {
                serializer.serialize_entry(key.as_str(), value)?;
            }
        } else {
            // if event
            for (key, value) in &self.values {
                if key.as_str() == "message" {
                    serializer.serialize_entry("msg", value)?;
                } else {
                    serializer.serialize_entry(key.as_str(), value)?;
                }
            }
        }

        serializer.end()
    }
}

impl fmt::Debug for JsonVisitor<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("JsonVisitor {{ values: {:?} }}", self.values))
    }
}

impl Visit for JsonVisitor<'_> {
    #[cfg(tracing_unstable)]
    fn record_value(&mut self, field: &Field, value: valuable_crate::Value<'_>) {
        let name = field.name();

        let Ok(value) = serde_json::to_value(valuable_serde::Serializable::new(value)) else {
            return;
        };

        if name == "_f"
            && let serde_json::Value::Object(map) = value
        {
            for (name, value) in map {
                self.values.push((StrString::String(name), value));
            }
        } else {
            self.values.push((StrString::Str(name), value));
        }
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.values
            .push((StrString::Str(field.name()), serde_json::Value::from(value)));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.values
            .push((StrString::Str(field.name()), serde_json::Value::from(value)));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.values
            .push((StrString::Str(field.name()), serde_json::Value::from(value)));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.values
            .push((StrString::Str(field.name()), serde_json::Value::from(value)));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "_n" {
            self.set_name(value.to_string());
        } else {
            self.values
                .push((StrString::Str(field.name()), serde_json::Value::from(value)));
        }
    }

    fn record_bytes(&mut self, field: &Field, value: &[u8]) {
        self.values
            .push((StrString::Str(field.name()), serde_json::Value::from(value)));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        match field.name() {
            name if name.starts_with("r#") => {
                self.values.push((
                    StrString::Str(&name[2..]),
                    serde_json::Value::from(format!("{value:?}")),
                ));
            }
            name => {
                self.values.push((
                    StrString::Str(name),
                    serde_json::Value::from(format!("{value:?}")),
                ));
            }
        }
    }
}
