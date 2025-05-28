use std::error::Error;
use std::time::{Duration, SystemTime};

use blake2::digest::{
    FixedOutput, Mac,
    generic_array::{GenericArray, typenum},
};
use bytes::{BufMut, Bytes, BytesMut};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};

pub fn generate_signed(
    claims: &[u8],
    from_now_secs: u64,
    secret_key: [u8; 32],
) -> Result<Bytes, Box<dyn Error>> {
    match SystemTime::now().checked_add(Duration::from_secs(from_now_secs)) {
        Some(future_time) => {
            let exp_as_bytes = (future_time
                .duration_since(SystemTime::UNIX_EPOCH)?
                .as_secs())
            .to_be_bytes();

            let singing_key: SigningKey = ed25519_dalek::SigningKey::from_bytes(&secret_key);

            let mut buf = BytesMut::new();

            buf.put(&exp_as_bytes[..]);
            buf.put(&claims[..]);

            let signature = singing_key.sign(&buf[..]);

            let mut out = BytesMut::new();

            out.put(&exp_as_bytes[..]);
            out.put(&signature.to_bytes()[..]);
            out.put(&claims[..]);

            Ok(out.into())
        }
        None => Err("date is out of range".into()),
    }
}

pub fn verify_signed<'a>(
    token: &'a [u8],
    public_key: [u8; 32],
) -> Result<&'a [u8], Box<dyn Error>> {
    let exp_as_bytes: [u8; 8] = token[0..8].try_into()?;
    let exp = u64::from_be_bytes(exp_as_bytes);

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();

    if exp < now {
        return Err("token is expired".into());
    }

    let claims: &'a [u8] = &token[8 + 64..];

    let mut buf = BytesMut::new();

    buf.put(&exp_as_bytes[..]);
    buf.put(&claims[..]);

    let signature_bytes: [u8; 64] = token[8..8 + 64].try_into()?;
    let signature = Signature::from_bytes(&signature_bytes);
    let verifying_key = VerifyingKey::from_bytes(&public_key)?;

    verifying_key.verify(&buf, &signature)?;

    Ok(claims)
}

#[inline(always)]
pub fn generate_hmac(
    claims: &[u8],
    from_now_secs: u64,
    key: [u8; 32],
) -> Result<Bytes, Box<dyn std::error::Error>> {
    match SystemTime::now().checked_add(Duration::from_secs(from_now_secs)) {
        Some(future_time) => {
            let exp_as_bytes = future_time
                .duration_since(SystemTime::UNIX_EPOCH)?
                .as_secs()
                .to_be_bytes();

            let hmac = blake2::Blake2sMac256::new_from_slice(&key[..])?
                .chain_update(&exp_as_bytes)
                .chain_update(&claims)
                .finalize_fixed();

            let mut buf = BytesMut::new();

            buf.put(&exp_as_bytes[..]);
            buf.put(&hmac[..]);
            buf.put(claims);

            Ok(buf.into())
        }
        None => Err("date is out of range".into()),
    }
}

#[inline(always)]
pub fn verify_hmac<'a>(
    token: &'a [u8],
    key: [u8; 32],
) -> Result<&'a [u8], Box<dyn std::error::Error>> {
    let exp_as_bytes: [u8; 8] = token[0..8].try_into()?;
    let exp = u64::from_be_bytes(exp_as_bytes);

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();

    if exp < now {
        return Err("token is expired".into());
    }

    let claims: &'a [u8] = &token[8 + 32..];

    let comp = blake2::Blake2sMac256::new_from_slice(&key)?
        .chain_update(&exp_as_bytes)
        .chain_update(&claims)
        .finalize_fixed();

    let hmac = GenericArray::<u8, typenum::U32>::from_slice(&token[8..8 + 32]);

    if &comp == hmac {
        Ok(claims)
    } else {
        return Err("invalid token".into());
    }
}

#[cfg(test)]
mod test {
    use rand::rngs::OsRng;

    use super::*;

    const HMAC_KEY: [u8; 32] = [0u8; 32];

    #[test]
    fn hmac() -> Result<(), Box<dyn std::error::Error>> {
        let token = generate_hmac(b"test", 60 * 60 * 24, HMAC_KEY)?;
        let payload = verify_hmac(&token[..], HMAC_KEY)?;

        assert_eq!(payload, b"test");

        Ok(())
    }

    #[test]
    fn signed() -> Result<(), Box<dyn std::error::Error>> {
        let mut rng = OsRng;

        let signing_key = ed25519_dalek::SigningKey::generate(&mut rng);
        let verifying_key = signing_key.verifying_key();

        let token = generate_signed(b"test", 60 * 60 * 24, signing_key.to_bytes())?;
        let payload = verify_signed(&token[..], verifying_key.to_bytes())?;

        assert_eq!(payload, b"test");

        Ok(())
    }
}
