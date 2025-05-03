use std::sync::Arc;

use cbwaw::{
    Auth, AuthClient, AuthConfig, DefaultCipherSuite, OsRng, ServerSetup, login, registration,
};
use saferlmdb::EnvBuilder;

#[test]
fn integration() -> Result<(), Box<dyn std::error::Error>> {
    let mut rng = OsRng;
    let setup = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

    // registration
    let (state, message) = registration::client_start(b"asdf1234").unwrap();
    let message = registration::server_start(&setup, b"sean", &message).unwrap();
    let message = registration::client_finish(b"asdf1234", &state, &message).unwrap();
    let password_file = registration::server_finish(&message).unwrap();

    // login
    let (client_state, message) = login::client_start(b"asdf1234").unwrap();
    let (server_state, message) =
        login::server_start(&setup, b"sean", &password_file, &message).unwrap();
    let (message, session_key) =
        login::client_finish(b"asdf1234", &client_state, &message).unwrap();
    let encrypted_token =
        login::server_finish(&[0u8; 16], &message, &server_state, b"test key").unwrap();

    let token = login::decrypt_token(&encrypted_token, &session_key).unwrap();
    assert_eq!(token.len(), 57);

    // full

    let mut rng = OsRng;
    let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

    std::fs::create_dir_all("./.ordinary/store")?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(10485760).unwrap();
        env_builder.set_maxdbs(7).unwrap();
        env_builder
            .open("./.ordinary/store", saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    let auth = Arc::new(Auth::new(
        "test.example.com".into(),
        AuthConfig {},
        b"test key",
        [0u8; 32],
        env.clone(),
        opaque,
    )?);

    // registration start
    let (state, req) = AuthClient::registration_start_req(b"username", b"password")?;
    let res = auth.registration_start(req)?;

    // registration finish
    let (private_key, req) =
        AuthClient::registration_finish_req(b"username", b"password", &state, &res)?;
    let res = auth.registration_finish(req)?;

    let (mfa_code, _) =
        AuthClient::decrypt_totp_mfa(res, private_key, "test".into(), "username".into())?;

    // login start
    let (state, req) = AuthClient::login_start_req(b"username", b"password")?;
    let res = auth.login_start(req)?;

    // login finish
    let (req, session_key) =
        AuthClient::login_finish_req(b"username", b"password", mfa_code, &state, &res)?;
    let res = auth.login_finish(req)?;

    let refresh_token = AuthClient::decrypt_token(res, &session_key)?;
    let _user_uuid: [u8; 16] = refresh_token[41..57].try_into()?;

    assert_eq!(refresh_token.len(), 57);

    Ok(())
}
