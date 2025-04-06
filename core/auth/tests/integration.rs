use cbwaw::{login, registration, DefaultCipherSuite, OsRng, ServerSetup};

#[test]
fn integration() {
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
}
