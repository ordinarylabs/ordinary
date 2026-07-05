// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use serde::ser::SerializeMap;
use std::collections::BTreeMap;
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
    values: BTreeMap<&'a str, serde_json::Value>,
}

impl JsonVisitor<'_> {
    pub fn new() -> Self {
        Self {
            i: None,
            values: BTreeMap::new(),
        }
    }

    pub fn set_i(&mut self, i: usize) {
        self.i = Some(i);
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
                serializer.serialize_entry(key, value)?;
            }
        } else {
            // if event
            for (key, value) in &self.values {
                if key == &"message" {
                    serializer.serialize_entry("msg", value)?;
                } else {
                    serializer.serialize_entry(key, value)?;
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
        let Ok(value) = serde_json::to_value(valuable_serde::Serializable::new(value)) else {
            return;
        };

        self.values.insert(field.name(), value);
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.values
            .insert(field.name(), serde_json::Value::from(value));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.values
            .insert(field.name(), serde_json::Value::from(value));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.values
            .insert(field.name(), serde_json::Value::from(value));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.values
            .insert(field.name(), serde_json::Value::from(value));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.values
            .insert(field.name(), serde_json::Value::from(value));
    }

    fn record_bytes(&mut self, field: &Field, value: &[u8]) {
        self.values
            .insert(field.name(), serde_json::Value::from(value));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        match field.name() {
            name if name.starts_with("r#") => {
                self.values
                    .insert(&name[2..], serde_json::Value::from(format!("{value:?}")));
            }
            name => {
                self.values
                    .insert(name, serde_json::Value::from(format!("{value:?}")));
            }
        }
    }
}
