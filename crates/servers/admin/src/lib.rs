#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::cast_precision_loss,
    clippy::match_wildcard_for_single_variants,
    clippy::similar_names
)]

/// Client components for facilitating interaction with [`Admin`]
#[cfg(feature = "client")]
pub mod client;

/// Server components for setting up an [`Admin`]
#[cfg(feature = "server")]
pub mod server;

fn permissions_field(idx: u8) -> notatype::Field {
    notatype::Field {
        idx,
        name: "permissions".into(),
        kind: notatype::Kind::List {
            kind: Box::new(notatype::Kind::Enum {
                name: "permissions".into(),
                opts: vec![
                    notatype::EnumOpt {
                        idx: 0,
                        name: "admin".into(),
                    },
                    notatype::EnumOpt {
                        idx: 1,
                        name: "read".into(),
                    },
                    notatype::EnumOpt {
                        idx: 2,
                        name: "write".into(),
                    },
                    notatype::EnumOpt {
                        idx: 3,
                        name: "update".into(),
                    },
                    notatype::EnumOpt {
                        idx: 4,
                        name: "upload".into(),
                    },
                    notatype::EnumOpt {
                        idx: 5,
                        name: "install".into(),
                    },
                    notatype::EnumOpt {
                        idx: 6,
                        name: "deploy".into(),
                    },
                    notatype::EnumOpt {
                        idx: 7,
                        name: "bridge".into(),
                    },
                    notatype::EnumOpt {
                        idx: 8,
                        name: "kill".into(),
                    },
                    notatype::EnumOpt {
                        idx: 9,
                        name: "erase".into(),
                    },
                ],
            }),
        },
        ..Default::default()
    }
}

#[must_use]
pub fn admin_invite_claims() -> Vec<notatype::Field> {
    vec![
        notatype::Field {
            idx: 1,
            name: "account".into(),
            kind: notatype::Kind::String,
            ..Default::default()
        },
        notatype::Field {
            idx: 2,
            name: "domain".into(),
            kind: notatype::Kind::String,
            ..Default::default()
        },
        permissions_field(3),
    ]
}

#[must_use]
pub fn admin_account_claims() -> Vec<notatype::Field> {
    vec![
        notatype::Field {
            idx: 1,
            name: "domain".into(),
            kind: notatype::Kind::String,
            ..Default::default()
        },
        permissions_field(2),
    ]
}
