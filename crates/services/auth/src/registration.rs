// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::DefaultCipherSuite;

use bytes::Bytes;
#[cfg(feature = "client")]
use opaque_ke::{ClientRegistration, ClientRegistrationFinishParameters, RegistrationResponse};
#[cfg(feature = "server")]
use opaque_ke::{RegistrationRequest, RegistrationUpload, ServerRegistration, ServerSetup};

#[cfg(feature = "client")]
use crate::OrdinaryAuthClientError;
#[cfg(feature = "server")]
use crate::OrdinaryAuthServerError;

#[cfg(feature = "client")]
use opaque_rand::rngs::OsRng;

/// message
#[cfg(feature = "server")]
pub fn server_start(
    setup: &ServerSetup<DefaultCipherSuite>,
    account_name: &str,
    client_start: &[u8],
) -> Result<Bytes, OrdinaryAuthServerError> {
    let start_result = ServerRegistration::<DefaultCipherSuite>::start(
        setup,
        RegistrationRequest::deserialize(client_start)?,
        account_name.as_bytes(),
    )?;

    Ok(Bytes::copy_from_slice(
        &start_result.message.serialize()[..],
    ))
}

/// `password_file`
#[cfg(feature = "server")]
pub fn server_finish(client_finish: &[u8]) -> Result<Vec<u8>, OrdinaryAuthServerError> {
    let registration_upload = RegistrationUpload::<DefaultCipherSuite>::deserialize(client_finish)?;

    let password_file = ServerRegistration::finish(registration_upload);

    Ok(password_file.serialize().to_vec())
}

/// (state, message)
#[cfg(feature = "client")]
pub fn client_start(password: &[u8]) -> Result<(Vec<u8>, Vec<u8>), OrdinaryAuthClientError> {
    let mut rng = OsRng;
    let start = ClientRegistration::<DefaultCipherSuite>::start(&mut rng, password)?;

    Ok((
        start.state.serialize().to_vec(),
        start.message.serialize().to_vec(),
    ))
}

/// message
#[cfg(feature = "client")]
pub fn client_finish(
    password: &[u8],
    client_state: &[u8],
    server_message: &[u8],
) -> Result<Bytes, OrdinaryAuthClientError> {
    let client_state = ClientRegistration::<DefaultCipherSuite>::deserialize(client_state)?;

    let mut rng = OsRng;

    let finish = client_state.finish(
        &mut rng,
        password,
        RegistrationResponse::deserialize(server_message)?,
        ClientRegistrationFinishParameters::default(),
    )?;

    Ok(Bytes::copy_from_slice(&finish.message.serialize()[..]))
}
