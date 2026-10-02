// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::{ExtensionOperation, HostExtensionConfig};
use ordinary_types::{Field, Kind};
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub static NATIVE_HTTP_CONFIG: LazyLock<HostExtensionConfig> = LazyLock::new(|| {
    let mut ops = BTreeMap::new();

    ops.insert(
        "get".to_string(),
        ExtensionOperation {
            id: 0,
            input: Kind::Object {
                name: "get_req".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "url".into(),
                        kind: Kind::Url,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "headers".into(),
                        kind: Kind::List {
                            kind: Box::new(Kind::Object {
                                name: "get_header".into(),
                                fields: vec![
                                    Field {
                                        idx: 0,
                                        name: "name".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        idx: 1,
                                        name: "value".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                ],
                            }),
                        },
                        ..Default::default()
                    },
                ],
            },
            output: Kind::Blob,
            ..Default::default()
        },
    );

    ops.insert(
        "post".to_string(),
        ExtensionOperation {
            id: 1,
            input: Kind::Object {
                name: "post_req".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "url".into(),
                        kind: Kind::Url,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "headers".into(),
                        kind: Kind::List {
                            kind: Box::new(Kind::Object {
                                name: "post_header".into(),
                                fields: vec![
                                    Field {
                                        idx: 0,
                                        name: "name".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        idx: 1,
                                        name: "value".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                ],
                            }),
                        },
                        ..Default::default()
                    },
                    Field {
                        idx: 2,
                        name: "body".into(),
                        kind: Kind::Blob,
                        ..Default::default()
                    },
                ],
            },
            output: Kind::Blob,
            ..Default::default()
        },
    );

    ops.insert(
        "put".to_string(),
        ExtensionOperation {
            id: 2,
            input: Kind::Object {
                name: "put_req".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "url".into(),
                        kind: Kind::Url,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "headers".into(),
                        kind: Kind::List {
                            kind: Box::new(Kind::Object {
                                name: "put_header".into(),
                                fields: vec![
                                    Field {
                                        idx: 0,
                                        name: "name".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        idx: 1,
                                        name: "value".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                ],
                            }),
                        },
                        ..Default::default()
                    },
                    Field {
                        idx: 2,
                        name: "body".into(),
                        kind: Kind::Blob,
                        ..Default::default()
                    },
                ],
            },
            output: Kind::Blob,
            ..Default::default()
        },
    );

    ops.insert(
        "patch".to_string(),
        ExtensionOperation {
            id: 3,
            input: Kind::Object {
                name: "patch_req".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "url".into(),
                        kind: Kind::Url,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "headers".into(),
                        kind: Kind::List {
                            kind: Box::new(Kind::Object {
                                name: "patch_header".into(),
                                fields: vec![
                                    Field {
                                        idx: 0,
                                        name: "name".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        idx: 1,
                                        name: "value".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                ],
                            }),
                        },
                        ..Default::default()
                    },
                    Field {
                        idx: 2,
                        name: "body".into(),
                        kind: Kind::Blob,
                        ..Default::default()
                    },
                ],
            },
            output: Kind::Blob,
            ..Default::default()
        },
    );

    ops.insert(
        "delete".to_string(),
        ExtensionOperation {
            id: 4,
            input: Kind::Object {
                name: "delete_req".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "url".into(),
                        kind: Kind::Url,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "headers".into(),
                        kind: Kind::List {
                            kind: Box::new(Kind::Object {
                                name: "delete_header".into(),
                                fields: vec![
                                    Field {
                                        idx: 0,
                                        name: "name".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        idx: 1,
                                        name: "value".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                ],
                            }),
                        },
                        ..Default::default()
                    },
                ],
            },
            output: Kind::Blob,
            ..Default::default()
        },
    );

    ops.insert(
        "head".to_string(),
        ExtensionOperation {
            id: 5,
            input: Kind::Object {
                name: "head_req".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "url".into(),
                        kind: Kind::Url,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "headers".into(),
                        kind: Kind::List {
                            kind: Box::new(Kind::Object {
                                name: "head_header".into(),
                                fields: vec![
                                    Field {
                                        idx: 0,
                                        name: "name".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        idx: 1,
                                        name: "value".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                ],
                            }),
                        },
                        ..Default::default()
                    },
                ],
            },
            output: Kind::Void,
            ..Default::default()
        },
    );

    ops.insert(
        "query".to_string(),
        ExtensionOperation {
            id: 6,
            input: Kind::Object {
                name: "query_req".into(),
                fields: vec![
                    Field {
                        idx: 0,
                        name: "url".into(),
                        kind: Kind::Url,
                        ..Default::default()
                    },
                    Field {
                        idx: 1,
                        name: "headers".into(),
                        kind: Kind::List {
                            kind: Box::new(Kind::Object {
                                name: "query_header".into(),
                                fields: vec![
                                    Field {
                                        idx: 0,
                                        name: "name".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        idx: 1,
                                        name: "value".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                ],
                            }),
                        },
                        ..Default::default()
                    },
                ],
            },
            output: Kind::Void,
            ..Default::default()
        },
    );

    HostExtensionConfig {
        registry: Some("native".into()),
        name: Some("http".into()),
        ops: Some(ops),
        ..Default::default()
    }
});
