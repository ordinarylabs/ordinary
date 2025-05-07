use std::sync::Arc;

use cbwaw::{
    AccessToken, Auth, AuthClient, AuthConfig, DefaultCipherSuite, OsRng, RefreshToken, ServerSetup,
};
use notatype::Kind;
use saferlmdb::EnvBuilder;

#[test]
fn integration() -> Result<(), Box<dyn std::error::Error>> {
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

    let (tx, _) = flume::unbounded();

    let auth = Arc::new(Auth::new(
        "test.example.com".into(),
        AuthConfig {
            refresh_token: RefreshToken {
                lifetime: 60 * 60 * 24,
            },
            access_token: AccessToken {
                lifetime: 60 * 60 * 24,
                definition: Kind::Bool,
            },

            on_register: vec![],
        },
        b"test key",
        [0u8; 32],
        env.clone(),
        opaque,
        tx,
    )?);

    // registration start
    let (state, req) = AuthClient::registration_start_req(b"username", b"password")?;
    let res = auth.registration_start(req)?;

    // registration finish
    let (private_key, req) =
        AuthClient::registration_finish_req(b"username", b"password", &state, &res)?;
    let res = auth.registration_finish(req)?;

    let mfa_code =
        AuthClient::decrypt_totp_mfa_code(res, private_key, "test".into(), "username".into())?;

    // login start
    let (state, req) = AuthClient::login_start_req(b"username", b"password")?;
    let res = auth.login_start(req)?;

    // login finish
    let (req, session_key) =
        AuthClient::login_finish_req(b"username", b"password", mfa_code, &state, &res)?;
    let res = auth.login_finish(req)?;

    let refresh_token = AuthClient::decrypt_token(res, &session_key)?;

    assert_eq!(refresh_token.len(), 48);

    Ok(())
}
