use crate::Core;
use bytes::{BufMut, Bytes, BytesMut};
use cbwaw::token;
use saferlmdb::WriteTransaction;

/// delete[token[action.hmac.exp.user_uuid.group_uuid]parent.kind.object]
/// - token
///     - action: 1 byte
///     - hmac: 32 bytes
///     - exp: 8 bytes
///     - user_uuid: 16 bytes
///     - group_uuid: 16 bytes
/// - h
///     - parent: 16 bytes
///     - kind: 1 byte (max 128 entities)
/// - object:
///     - object: ..
pub fn req(
    access_token: &[u8],
    parent_uuid: &[u8; 16],
    kind: u8,
    object_uuid: &[u8; 16],
) -> Result<Bytes, Box<dyn std::error::Error>> {
    let mut buf = BytesMut::new();

    buf.put(&access_token[..]);

    buf.put(&parent_uuid[..]);
    buf.put_u8(kind);
    buf.put(&object_uuid[..]);

    Ok(buf.into())
}

pub fn handle(core: &Core, bytes: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
    let len = bytes.len();

    if len < 73 {
        return Err("req does not include access token".into());
    }

    let (_, group_uuid) = token::verify_with_group(0, &bytes[0..73], core.token_key)?;

    let parent_uuid: [u8; 16] = bytes[73..89].try_into()?;
    let kind = bytes[89];
    let object_uuid: [u8; 16] = bytes[90..106].try_into()?;

    let mut key = [0u8; 33];

    key[0..16].copy_from_slice(&parent_uuid[..]);
    key[16] = kind;
    key[17..33].copy_from_slice(&object_uuid[..]);

    let txn = WriteTransaction::new(core.env.clone())?;

    {
        let mut access = txn.access();

        let mut group_rule: [u8; 33] = [0u8; 33];

        // setting values for access check
        group_rule[0..16].copy_from_slice(&parent_uuid[..]);
        group_rule[16..32].copy_from_slice(&group_uuid[..]);
        // read/write
        group_rule[32] = 0;

        // check the parent group for read/write permission
        access.get::<[u8; 33], [u8]>(&core.group_db.clone(), &group_rule)?;

        // set the base group rule for deletion
        group_rule[0..16].copy_from_slice(&object_uuid[..]);
        group_rule[16..32].copy_from_slice(&group_uuid[..]);

        // read
        group_rule[32] = 1;
        // delete read rule for object
        access.del_key(&core.group_db, &group_rule)?;

        // read/write
        group_rule[32] = 0;
        // delete read/write rule for object
        match access.del_key(&core.group_db, &group_rule) {
            Ok(_) => (),
            Err(_) => (),
        };

        // delete object
        access.del_key(&core.object_db, &key)?;
    }

    txn.commit()?;

    Ok(Bytes::new())
}
