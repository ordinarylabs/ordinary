use std::{collections::BTreeMap, path::Path, sync::Arc};

use bytes::{BufMut, BytesMut};
use configinator::{ModelConfig, UuidVersion};
use notatype::{Field, Kind};
use saferlmdb::EnvBuilder;
use stewball::{RefDepth, Storage};

#[test]
fn all() -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all("./store")?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(16384 * 2560).unwrap();
        env_builder.set_maxdbs(10).unwrap();
        env_builder
            .open("./store", saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    let model_configs = vec![
        ModelConfig {
            idx: 0,
            name: "user".into(),
            fields: vec![
                Field {
                    idx: 1,
                    name: "username".into(),
                    kind: Kind::String,
                    indexed: Some(true),
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
                Field {
                    idx: 2,
                    name: "chats".into(),
                    kind: Kind::Ref {
                        model: "chat".into(),
                        field: "users".into(),
                        many: Some(true),
                    },
                    indexed: None,
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
                Field {
                    idx: 3,
                    name: "messages".into(),
                    kind: Kind::Ref {
                        model: "message".into(),
                        field: "user".into(),
                        many: Some(true),
                    },
                    indexed: None,
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
            ],
            uuid: None,
        },
        ModelConfig {
            idx: 1,
            name: "chat".into(),
            fields: vec![
                Field {
                    idx: 1,
                    name: "name".into(),
                    kind: Kind::String,
                    indexed: None,
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
                Field {
                    idx: 2,
                    name: "users".into(),
                    kind: Kind::Ref {
                        model: "user".into(),
                        field: "chats".into(),
                        many: Some(true),
                    },
                    indexed: None,
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
                Field {
                    idx: 3,
                    name: "messages".into(),
                    kind: Kind::Ref {
                        model: "message".into(),
                        field: "chat".into(),
                        many: Some(true),
                    },
                    indexed: None,
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
            ],
            uuid: Some(UuidVersion::V4),
        },
        ModelConfig {
            idx: 2,
            name: "message".into(),
            fields: vec![
                Field {
                    idx: 1,
                    name: "body".into(),
                    kind: Kind::String,
                    indexed: None,
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
                Field {
                    idx: 2,
                    name: "user".into(),
                    kind: Kind::Ref {
                        model: "user".into(),
                        field: "messages".into(),
                        many: None,
                    },
                    indexed: None,
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
                Field {
                    idx: 3,
                    name: "chat".into(),
                    kind: Kind::Ref {
                        model: "chat".into(),
                        field: "messages".into(),
                        many: None,
                    },
                    indexed: None,
                    queryable: None,
                    searchable: None,
                    mapping: None,
                    doc: None,
                    encrypted: None,
                    compressed: None,
                },
            ],
            uuid: Some(UuidVersion::V7),
        },
    ];

    let content_defs = vec![];

    let storage = Storage::new(
        model_configs,
        content_defs,
        [0u8; 32],
        env,
        &Path::new("store").join("search"),
        false,
    )?;

    let mut user_uuids = vec![];

    for username in vec!["first_user", "second_user", "third_user"] {
        let mut user_buffer = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
        let mut user_buffer_vec = user_buffer.start_vector();

        user_buffer_vec.push(username);

        let chats_vec = user_buffer_vec.start_vector();
        chats_vec.end_vector();

        let messages_vec = user_buffer_vec.start_vector();
        messages_vec.end_vector();

        user_buffer_vec.end_vector();

        let uuid = storage.insert_model(0, user_buffer.view())?;
        user_uuids.push(uuid);
    }

    let mut chat_uuids = vec![];

    for chat in vec!["chat_1", "chat_2", "chat_3", "chat_4"] {
        let mut chat_buffer = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
        let mut chat_buffer_vec = chat_buffer.start_vector();

        chat_buffer_vec.push(chat);

        let mut users_vec = chat_buffer_vec.start_vector();

        match chat {
            "chat_1" => {
                users_vec.push(&user_uuids[0][..]);
                users_vec.push(&user_uuids[1][..]);
            }
            "chat_2" => {
                users_vec.push(&user_uuids[0][..]);
                users_vec.push(&user_uuids[2][..]);
            }
            "chat_3" => {
                users_vec.push(&user_uuids[1][..]);
                users_vec.push(&user_uuids[2][..]);
            }
            "chat_4" => {
                users_vec.push(&user_uuids[0][..]);
                users_vec.push(&user_uuids[1][..]);
                users_vec.push(&user_uuids[2][..]);
            }
            _ => {}
        }

        users_vec.end_vector();

        let messages_vec = chat_buffer_vec.start_vector();
        messages_vec.end_vector();

        chat_buffer_vec.end_vector();

        let uuid = storage.insert_model(1, chat_buffer.view())?;
        chat_uuids.push(uuid);
    }

    let mut user_message_uuids = BTreeMap::new();
    let mut chat_message_uuids = BTreeMap::new();

    for message in vec!["hello", "hi", "sup"] {
        for (i, user_uuid) in user_uuids.iter().enumerate() {
            let curr_chat_uuids = match i {
                0 => vec![chat_uuids[0], chat_uuids[1], chat_uuids[3]],
                1 => vec![chat_uuids[0], chat_uuids[2], chat_uuids[3]],
                2 => vec![chat_uuids[1], chat_uuids[2], chat_uuids[3]],
                _ => vec![],
            };

            for chat_uuid in curr_chat_uuids {
                let mut message_buffer =
                    flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                let mut message_buffer_vec = message_buffer.start_vector();

                message_buffer_vec.push(message);
                message_buffer_vec.push(&user_uuid[..]);
                message_buffer_vec.push(&chat_uuid[..]);

                message_buffer_vec.end_vector();

                let uuid = storage.insert_model(2, message_buffer.view())?;

                user_message_uuids
                    .entry(user_uuid)
                    .or_insert(vec![])
                    .push(uuid);
                chat_message_uuids
                    .entry(chat_uuid)
                    .or_insert(vec![])
                    .push(uuid);
            }
        }
    }

    let user_ref_depth: RefDepth = RefDepth(vec![
        // chats
        (
            (2, 255, None),
            RefDepth(vec![
                // users
                (
                    (2, 255, None),
                    RefDepth(vec![
                        // chats
                        ((2, 0, None), RefDepth(vec![])),
                        // messages
                        ((3, 0, None), RefDepth(vec![])),
                    ]),
                ),
                // messages
                (
                    (3, 255, None),
                    RefDepth(vec![
                        // user
                        (
                            (2, 1, None),
                            RefDepth(vec![
                                // chats
                                ((2, 0, None), RefDepth(vec![])),
                                // messages
                                ((3, 0, None), RefDepth(vec![])),
                            ]),
                        ),
                        // chat
                        (
                            (3, 1, None),
                            RefDepth(vec![
                                // users
                                ((2, 0, None), RefDepth(vec![])),
                                // messages
                                ((3, 0, None), RefDepth(vec![])),
                            ]),
                        ),
                    ]),
                ),
            ]),
        ),
        // messages
        (
            (3, 255, None),
            RefDepth(vec![
                // user
                ((2, 0, None), RefDepth(vec![])),
                // chat
                ((3, 0, None), RefDepth(vec![])),
            ]),
        ),
    ]);

    for user_uuid in &user_uuids {
        let user_item = storage.get_model(0, 0, user_uuid, &user_ref_depth)?;
        let user_item_root = flexbuffers::Reader::get_root(&user_item[..])?;

        for (i, user_field) in user_item_root.as_vector().iter().enumerate() {
            match i {
                0 => {
                    // uuid
                    let mut uuid = BytesMut::new();

                    for uuid_byte in user_field.as_vector().iter() {
                        uuid.put_u8(uuid_byte.as_u8());
                    }

                    assert_eq!(&user_uuid[..], &uuid[..]);
                }
                1 => {
                    // username
                    println!("user username: {:?}", user_field.as_str());
                }
                2 => {
                    // chats
                    for chat in user_field.as_vector().iter() {
                        for (i, chat_field) in chat.as_vector().iter().enumerate() {
                            match i {
                                0 => {}
                                1 => {
                                    // chat name
                                    println!("user chat name: {:?}", chat_field.as_str());
                                }
                                _ => {}
                            }
                        }
                    }
                }
                3 => {
                    // messages
                    for message in user_field.as_vector().iter() {
                        for (i, message_field) in message.as_vector().iter().enumerate() {
                            match i {
                                0 => {}
                                1 => {
                                    // message body
                                    println!("user message body: {:?}", message_field.as_str());
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let chats_ref_depth: RefDepth = RefDepth(vec![
        // users
        (
            (2, 255, None),
            RefDepth(vec![
                // chats
                ((2, 0, None), RefDepth(vec![])),
                // messages
                ((3, 0, None), RefDepth(vec![])),
            ]),
        ),
        // messages
        (
            (3, 255, None),
            RefDepth(vec![
                // user
                (
                    (2, 1, None),
                    RefDepth(vec![
                        // chats
                        ((2, 0, None), RefDepth(vec![])),
                        // messages
                        ((3, 0, None), RefDepth(vec![])),
                    ]),
                ),
                // chat
                ((3, 0, None), RefDepth(vec![])),
            ]),
        ),
    ]);

    for chat_uuid in &chat_uuids {
        let chat_item = storage.get_model(1, 0, chat_uuid, &chats_ref_depth)?;
        let chat_item_root = flexbuffers::Reader::get_root(&chat_item[..])?;

        for (i, chat_field) in chat_item_root.as_vector().iter().enumerate() {
            match i {
                0 => {
                    // uuid
                    let mut uuid = BytesMut::new();

                    for uuid_byte in chat_field.as_vector().iter() {
                        uuid.put_u8(uuid_byte.as_u8());
                    }

                    assert_eq!(&chat_uuid[..], &uuid[..]);
                }
                1 => {
                    // name
                    println!("chat name: {:?}", chat_field.as_str());
                }
                2 => {
                    // users
                    for user in chat_field.as_vector().iter() {
                        for (i, user_field) in user.as_vector().iter().enumerate() {
                            match i {
                                0 => {}
                                1 => {
                                    println!("chat user username: {:?}", user_field.as_str());
                                }
                                _ => {}
                            }
                        }
                    }
                }
                3 => {
                    // messages
                    for message in chat_field.as_vector().iter() {
                        for (i, message_field) in message.as_vector().iter().enumerate() {
                            match i {
                                0 => {}
                                1 => {
                                    println!("chat message body: {:?}", message_field.as_str());
                                }
                                2 => {}
                                3 => {}
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // remove a user from a chat

    // add a user to a chat

    storage.delete_model(0, user_uuids[0])?;

    // verify their messages were deleted across all chats
    storage.delete_model(1, chat_uuids[0])?;

    // verify all the messages from chat were deleted

    let user_3_chat_4_message_uuid = user_message_uuids
        .get(&user_uuids[2])
        .unwrap()
        .last()
        .unwrap();

    storage.delete_model(2, *user_3_chat_4_message_uuid)?;

    // verify that the chat 4 doesn't still have a reference

    for (i, user_uuid) in user_uuids.iter().enumerate() {
        if i != 0 {
            storage.delete_model(0, *user_uuid)?;
        }
    }

    for (i, chat_uuid) in chat_uuids.iter().enumerate() {
        if i != 0 {
            storage.delete_model(1, *chat_uuid)?;
        }
    }

    // verify 0 messages, chats and users exist in storage

    Ok(())
}
