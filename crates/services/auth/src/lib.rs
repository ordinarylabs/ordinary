use argon2::Argon2;
use opaque_ke::ciphersuite::CipherSuite;

pub use opaque_ke::ServerSetup;
pub use rand::rngs::OsRng;

#[cfg(feature = "core")]
pub mod keys;

pub mod login;
pub mod registration;

#[cfg(feature = "core")]
pub mod token;

#[cfg(feature = "core")]
mod core;
#[cfg(feature = "core")]
pub use core::Auth;

#[cfg(feature = "core")]
pub mod recovery;

#[cfg(feature = "client")]
mod client;
#[cfg(feature = "client")]
pub use client::AuthClient;

pub struct DefaultCipherSuite;

impl CipherSuite for DefaultCipherSuite {
    type OprfCs = opaque_ke::Ristretto255;
    type KeGroup = opaque_ke::Ristretto255;
    type KeyExchange = opaque_ke::key_exchange::tripledh::TripleDh;

    type Ksf = Argon2<'static>;
}

pub const MAX_ACCOUNT_LEN: u8 = 255;
