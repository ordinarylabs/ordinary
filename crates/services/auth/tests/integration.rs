use std::{
    fs::remove_dir_all,
    sync::Arc,
    time::{Duration, SystemTime},
};

use bytes::{BufMut, BytesMut};
use cbwaw::{Auth, AuthClient, OsRng};
use ed25519_dalek::{SigningKey, ed25519::signature::SignerMut};
use saferlmdb::EnvBuilder;

#[test]
fn integration() -> Result<(), Box<dyn std::error::Error>> {
    remove_dir_all("./.ordinary")?;
    std::fs::create_dir_all("./.ordinary/store")?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(16384 * 2560).unwrap();
        env_builder.set_maxdbs(10).unwrap();
        env_builder
            .open("./.ordinary/store", saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    let auth = Arc::new(Auth::new(
        "test.example.com".into(),
        None,
        [0u8; 32],
        env.clone(),
    )?);

    // registration start
    let (state, req) = AuthClient::registration_start_req(b"account", b"password")?;
    let res = auth.registration_start(req)?;

    // registration finish
    let (private_key, req) =
        AuthClient::registration_finish_req(b"account", b"password", &state, &res)?;
    let (res, _) = auth.registration_finish(req)?;

    let mfa_code =
        AuthClient::decrypt_totp_mfa_code(res, private_key, "test".into(), "account".into())?;

    // login start
    let (state, req) = AuthClient::login_start_req(b"account", b"password")?;
    let res = auth.login_start(req)?;

    // client signing keys
    let mut signing_key: SigningKey = SigningKey::generate(&mut OsRng);
    let verifying_key = signing_key.verifying_key();

    // login finish
    let (req, session_key) = AuthClient::login_finish_req(
        b"account",
        b"password",
        mfa_code.clone(),
        &state,
        &res,
        Some(verifying_key.as_bytes()),
    )?;
    let res = auth.login_finish(req)?;

    let mut refresh_token: BytesMut = AuthClient::decrypt_token(res, &session_key)?.into();

    // client exp
    let exp = SystemTime::now()
        .checked_add(Duration::from_secs(5))
        .unwrap()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs() as u32;

    refresh_token.put_u32(exp);

    let signature = signing_key.sign(&refresh_token[..]);

    refresh_token.put(&signature.to_bytes()[..]);

    // get access
    let mut access_token: BytesMut = auth.access_get(refresh_token.into())?.into();

    // client exp
    let exp = SystemTime::now()
        .checked_add(Duration::from_secs(3))
        .unwrap()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs() as u32;

    access_token.put_u32(exp);

    let signature = signing_key.sign(&access_token[..]);

    access_token.put(&signature.to_bytes()[..]);

    let claims = auth.verify_access_token(&access_token[..])?;

    assert_eq!(claims.idx(0).as_vector().idx(0).as_vector().len(), 16);

    // !! without client signed tokens

    // login start
    let (state, req) = AuthClient::login_start_req(b"account", b"password")?;
    let res = auth.login_start(req)?;

    // login finish
    let (req, session_key) =
        AuthClient::login_finish_req(b"account", b"password", mfa_code, &state, &res, None)?;
    let res = auth.login_finish(req)?;

    let refresh_token = AuthClient::decrypt_token(res, &session_key)?;

    // get access
    let access_token = auth.access_get(refresh_token)?;

    let claims = auth.verify_access_token(&access_token[..])?;

    assert_eq!(claims.idx(0).as_vector().idx(0).as_vector().len(), 16);

    Ok(())
}
