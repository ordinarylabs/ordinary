use crate::Core;
use bytes::{BufMut, Bytes, BytesMut};
use cbwaw::token;
use saferlmdb::{put, WriteTransaction};

pub fn req(
    access_token: &[u8],
    uuid: &[u8; 16],
    permission: u8,
    add_or_remove: u8,
) -> Result<Bytes, Box<dyn std::error::Error>> {
    let mut buf = BytesMut::with_capacity(73 + 16 + 1 + 1);

    buf.put(access_token);
    buf.put(&uuid[..]);
    buf.put_u8(permission);
    buf.put_u8(add_or_remove);

    Ok(buf.into())
}

pub fn handle(core: &Core, bytes: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
    let len = bytes.len();

    if len < 73 {
        return Err("req does not include access token".into());
    }

    let (user_uuid, group_uuid) = token::verify_with_group(0, &bytes[0..73], core.token_key)?;

    let mut check: [u8; 33] = [0u8; 33];

    check[0..16].copy_from_slice(&user_uuid[..]);
    check[16..32].copy_from_slice(&group_uuid[..]);
    check[32] = 0;

    let mut rule: [u8; 33] = [0u8; 33];

    rule[0..16].copy_from_slice(&bytes[73..89]);
    rule[16..32].copy_from_slice(&group_uuid[..]);
    rule[32] = bytes[89];

    let add_or_remove = bytes[90];

    let txn = WriteTransaction::new(core.env.clone())?;

    {
        let mut access = txn.access();

        access.get::<[u8; 33], [u8]>(&core.group_db.clone(), &check)?;

        if add_or_remove == 0 {
            access.put::<[u8; 33], [u8]>(&core.group_db, &rule, &[], put::Flags::empty())?;
        } else {
            access.del_key(&core.group_db, &rule)?;
        }
    }

    txn.commit()?;

    Ok(Bytes::new())
}
