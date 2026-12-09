// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::time::SystemTime;

#[cfg(feature = "server")]
use crate::ZEROED_KEY;
use anyhow::bail;
use blake2::digest::KeyInit;
#[cfg(feature = "server")]
use blake2::digest::{FixedOutput, Mac};
#[cfg(feature = "server")]
use bytes::{BufMut, Bytes, BytesMut};
#[cfg(feature = "server")]
use std::time::Duration;

use crate::{EXP_LEN, MAC_LEN, SIG_LEN};
#[cfg(feature = "server")]
use ed25519_dalek::{Signature, VerifyingKey};
use flexbuffers::VectorReader;
#[cfg(feature = "server")]
use tracing::{Level, instrument};

/// returns Ok(false) if expired
pub fn check_exp(token: &[u8]) -> anyhow::Result<bool> {
    let exp = if token.len() > 8 {
        let exp_as_bytes: [u8; EXP_LEN] = token[0..EXP_LEN].try_into()?;
        u64::from_be_bytes(exp_as_bytes)
    } else {
        bail!("no exp on token");
    };

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();

    Ok(exp >= now)
}

pub fn get_exp(token: &[u8]) -> anyhow::Result<u64> {
    let exp = if token.len() > EXP_LEN {
        let exp_as_bytes: [u8; EXP_LEN] = token[0..EXP_LEN].try_into()?;
        u64::from_be_bytes(exp_as_bytes)
    } else {
        bail!("no exp on token");
    };

    Ok(exp)
}

#[cfg(feature = "server")]
pub fn generate_hmac(claims: &[u8], from_now_secs: u32, key: &[u8; 32]) -> anyhow::Result<Bytes> {
    match SystemTime::now().checked_add(Duration::from_secs(u64::from(from_now_secs))) {
        Some(future_time) => {
            let exp_as_bytes: [u8; EXP_LEN] = future_time
                .duration_since(SystemTime::UNIX_EPOCH)?
                .as_secs()
                .to_be_bytes();

            let hmac = blake2::Blake2sMac256::new_from_slice(key)?
                .chain_update(exp_as_bytes)
                .chain_update(claims)
                .finalize_fixed();

            let mut buf = BytesMut::new();

            buf.put(&exp_as_bytes[..]);
            buf.put(&hmac[..]);
            buf.put(claims);

            Ok(buf.into())
        }
        None => bail!("date is out of range"),
    }
}

pub fn extract_hmac_no_check<'a>(token: &'a [u8]) -> anyhow::Result<&'a [u8]> {
    if token.len() >= EXP_LEN + MAC_LEN {
        let claims: &'a [u8] = &token[EXP_LEN + MAC_LEN..];

        Ok(claims)
    } else {
        bail!("no signature for token")
    }
}

pub fn extract_claims_vec(claims: &[u8]) -> anyhow::Result<VectorReader<&[u8]>> {
    Ok(
        match flexbuffers::Reader::get_root(
            &claims[..claims
                .len()
                .checked_sub(EXP_LEN + SIG_LEN)
                .unwrap_or(claims.len())],
        ) {
            Ok(v) => v.as_vector(),
            Err(_) => flexbuffers::Reader::get_root(claims)?.as_vector(),
        },
    )
}

#[cfg(feature = "server")]
#[instrument(name = "server" skip_all, err(level = Level::WARN))]
pub fn verify_hmac<'a>(token: &'a [u8], key: &[u8; 32]) -> anyhow::Result<&'a [u8]> {
    let (exp, exp_as_bytes) = if token.len() > EXP_LEN {
        let exp_as_bytes: [u8; EXP_LEN] = token[0..EXP_LEN].try_into()?;
        (u64::from_be_bytes(exp_as_bytes), exp_as_bytes)
    } else {
        bail!("no exp on token");
    };

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();

    if exp < now {
        bail!("token is expired");
    }

    if token.len() >= EXP_LEN + MAC_LEN {
        let claims: &'a [u8] = &token[EXP_LEN + MAC_LEN..];

        let comp = blake2::Blake2sMac256::new_from_slice(key)?
            .chain_update(exp_as_bytes)
            .chain_update(claims)
            .finalize_fixed();

        if comp.as_slice() == &token[EXP_LEN..EXP_LEN + MAC_LEN] {
            Ok(claims)
        } else {
            bail!("invalid token")
        }
    } else {
        bail!("no token hmac")
    }
}

#[cfg(feature = "server")]
#[instrument(name = "client" skip_all, err(level = Level::WARN))]
pub fn verify_client_signature(token: &[u8], public_key: &[u8; 32]) -> anyhow::Result<()> {
    if public_key == &ZEROED_KEY {
        bail!("public key cannot be all 0s");
    }

    let client_exp_as_bytes =
        token[token.len() - (EXP_LEN + SIG_LEN)..token.len() - SIG_LEN].try_into()?;
    let client_exp = u64::from_be_bytes(client_exp_as_bytes);

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();

    if client_exp < now {
        bail!("client exp exceeded");
    }

    let signature_bytes: [u8; SIG_LEN] = token[token.len() - SIG_LEN..].try_into()?;

    let signature = Signature::from_bytes(&signature_bytes);
    let verifying_key = VerifyingKey::from_bytes(public_key)?;

    verifying_key.verify_strict(&token[..token.len() - SIG_LEN], &signature)?;

    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use getrandom::{SysRng, rand_core::UnwrapErr};

    const HMAC_KEY: [u8; 32] = [0u8; 32];

    #[test]
    fn hmac() -> anyhow::Result<()> {
        let token = generate_hmac(b"test", 60 * 60 * 24, &HMAC_KEY)?;
        let payload = verify_hmac(&token[..], &HMAC_KEY)?;

        assert_eq!(payload, b"test");

        Ok(())
    }

    #[test]
    fn signed() -> anyhow::Result<()> {
        let mut rng = UnwrapErr(SysRng);
        let signing_key: SigningKey = SigningKey::generate(&mut rng);
        let verifying_key = signing_key.verifying_key();

        let mut token: BytesMut = generate_hmac(b"test", 60 * 60 * 24, &HMAC_KEY)?.into();

        let exp = SystemTime::now()
            .checked_add(Duration::from_secs(5))
            .expect("time to work")
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs();
        token.put_u64(exp);

        let signature = signing_key.sign(&token[..]);
        token.put(&signature.to_bytes()[..]);

        verify_client_signature(&token, verifying_key.as_bytes())
    }
}
