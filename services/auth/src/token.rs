use std::time::{Duration, SystemTime};

use blake2::digest::{
    FixedOutput, Mac,
    generic_array::{GenericArray, typenum},
};
use bytes::{BufMut, Bytes, BytesMut};

#[inline(always)]
pub fn generate(
    payload: &[u8],
    from_now_secs: u64,
    key: &[u8],
) -> Result<Bytes, Box<dyn std::error::Error>> {
    match SystemTime::now().checked_add(Duration::from_secs(from_now_secs)) {
        Some(tmrw) => {
            let exp_as_bytes =
                (tmrw.duration_since(SystemTime::UNIX_EPOCH)?.as_secs()).to_be_bytes();

            let hmac = blake2::Blake2sMac256::new_from_slice(key)?
                .chain_update(&exp_as_bytes)
                .chain_update(&payload)
                .finalize_fixed();

            let mut buf = BytesMut::with_capacity(73);

            buf.put(&exp_as_bytes[..]);
            buf.put(&hmac[..]);
            buf.put(payload);

            Ok(buf.into())
        }
        None => Err("date is out of range".into()),
    }
}

#[inline(always)]
pub fn verify<'a>(token: &'a [u8], key: &[u8]) -> Result<&'a [u8], Box<dyn std::error::Error>> {
    let exp_as_bytes: [u8; 8] = token[0..8].try_into()?;
    let exp = u64::from_be_bytes(exp_as_bytes);

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();

    if exp < now {
        return Err("token is expired".into());
    }

    let payload: &'a [u8] = &token[40..];

    let comp = blake2::Blake2sMac256::new_from_slice(&key)?
        .chain_update(&exp_as_bytes)
        .chain_update(&payload)
        .finalize_fixed();

    let hmac = GenericArray::<u8, typenum::U32>::from_slice(&token[8..40]);

    if &comp == hmac {
        Ok(payload)
    } else {
        return Err("invalid token".into());
    }
}

#[cfg(test)]
mod test {
    use super::*;

    const TEST_KEY: &'static [u8] = b"test key";

    #[test]
    fn token() -> Result<(), Box<dyn std::error::Error>> {
        let token = generate(b"test", 60 * 60 * 24, TEST_KEY)?;
        let payload = verify(&token[..], TEST_KEY)?;

        assert_eq!(payload, b"test");

        Ok(())
    }
}
