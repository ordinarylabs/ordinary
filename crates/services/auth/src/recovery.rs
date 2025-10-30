use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use bytes::Bytes;
use std::error::Error;

pub fn generate_codes() -> Result<(Bytes, String), Box<dyn Error>> {
    // total len == 110
    let mut recovery_codes = String::new();

    let mut recovery_code_hashes_builder =
        flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
    let mut recovery_code_hashes_builder_vec = recovery_code_hashes_builder.start_vector();

    // todo: have a second KDF'd hashed set of recovery codes
    // todo: so that user experiences one code entry, but the
    // todo: SHA256 of the code is checked on `start_` request.
    // todo: (both are cleaned up on finish).
    //
    // ?? this approach should prevent an active attacker from
    // ?? determining the actual recovery code, which is needed
    // ?? to complete any recovery step.
    //
    // !! stored as:
    // !! - start, Argon2(SHA256(recovery_code))[]
    // !! - finish, Argon2(recovery_code)[]
    //
    // * any time the plaintext recovery_code is sent, it should
    // * be deleted, even if the recovery operation fails.

    let argon2 = Argon2::default();

    for _ in 0..5 {
        // len == 22
        let random_code = SaltString::generate(&mut OsRng);
        recovery_codes = format!("{recovery_codes}{}", random_code.as_str());

        let salt = SaltString::generate(&mut OsRng);

        // len == 11
        let mut code1 = String::new();
        let mut code2 = String::new();

        for (i, c) in random_code.to_string().chars().enumerate() {
            if i < 11 {
                code1 = format!("{code1}{c}");
            } else {
                code2 = format!("{code2}{c}");
            }
        }

        let recovery_code1_hash = argon2
            .hash_password(code1.as_bytes(), &salt)
            .unwrap()
            .to_string();

        let recovery_code2_hash = argon2
            .hash_password(code2.as_bytes(), &salt)
            .unwrap()
            .to_string();

        recovery_code_hashes_builder_vec.push(recovery_code1_hash.as_str());
        recovery_code_hashes_builder_vec.push(recovery_code2_hash.as_str());
    }

    recovery_code_hashes_builder_vec.end_vector();

    Ok((
        Bytes::copy_from_slice(recovery_code_hashes_builder.view()),
        recovery_codes,
    ))
}

pub fn check_code(recovery_code: &[u8], stored_codes: &[u8]) -> Result<bool, Box<dyn Error>> {
    let recovery_codes_root = flexbuffers::Reader::get_root(stored_codes)?;

    let argon2 = Argon2::default();
    let mut is_valid_recovery_code = false;

    for hashed_recovery_code in recovery_codes_root.as_vector().iter() {
        if let Ok(parsed_hash) = PasswordHash::new(hashed_recovery_code.as_str()) {
            if let Ok(_) = argon2.verify_password(&recovery_code[..], &parsed_hash) {
                is_valid_recovery_code = true;
                break;
            }
        }
    }

    Ok(is_valid_recovery_code)
}

pub fn consume_code(
    recovery_code: &[u8],
    stored_codes: &[u8],
) -> Result<(bool, Bytes), Box<dyn Error>> {
    let recovery_codes_root = flexbuffers::Reader::get_root(stored_codes)?;

    let mut write_recovery_codes =
        flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
    let mut write_recovery_codes_vec = write_recovery_codes.start_vector();

    let argon2 = Argon2::default();
    let mut is_valid_recovery_code = false;

    for hashed_recovery_code in recovery_codes_root.as_vector().iter() {
        if let Ok(parsed_hash) = PasswordHash::new(hashed_recovery_code.as_str()) {
            if !is_valid_recovery_code {
                if let Ok(_) = argon2.verify_password(&recovery_code[..], &parsed_hash) {
                    is_valid_recovery_code = true;
                } else {
                    write_recovery_codes_vec.push(hashed_recovery_code.as_str());
                }
            } else {
                write_recovery_codes_vec.push(hashed_recovery_code.as_str());
            }
        }
    }

    write_recovery_codes_vec.end_vector();

    Ok((
        is_valid_recovery_code,
        Bytes::copy_from_slice(write_recovery_codes.view()),
    ))
}
