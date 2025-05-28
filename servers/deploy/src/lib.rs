use cbwaw::{Auth, AuthClient, DefaultCipherSuite, OsRng, ServerSetup};
use configinator::{AccessTokenConfig, AuthConfig, RefreshTokenConfig};
use insightful::{Monitor, MonitorConfig};
use serde::{Deserialize, Serialize};
use stewball::saferlmdb::{self, EnvBuilder, Environment};

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;

mod client;
mod server;

pub use client::AdminClient;

pub struct Admin {
    auth: Arc<Auth>,
    env: Arc<Environment>,
    config: DeploymentEnvConfig,
}

#[derive(Deserialize, Serialize)]
pub struct DeploymentEnvConfig {
    name: String,
    port: String,
}

impl Admin {
    pub fn init(
        env_name: &str,
        port: &str,
        password: &str,
    ) -> Result<(String, Vec<u8>), Box<dyn std::error::Error>> {
        let config = DeploymentEnvConfig {
            name: env_name.to_string(),
            port: port.to_string(),
        };
        let config_file = serde_json::to_string(&config)?;

        let mut rng = OsRng;
        let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);
        let serialized = opaque.serialize();

        let str_path = format!("./.ordinary/environments/{}/data", env_name);
        let path = Path::new(&str_path);

        if path.exists() {
            return Err("environment already initialized".into());
        }

        fs::create_dir_all(path)?;
        fs::write(
            format!("./.ordinary/environments/{}/config.json", env_name),
            config_file,
        )?;
        fs::write(
            format!("./.ordinary/environments/{}/opaque", env_name),
            serialized,
        )?;

        let admin = Admin::new(&env_name)?;

        let (state, reg_start_req) =
            AuthClient::registration_start_req(b"root", password.as_bytes())?;
        let reg_start_res = admin.auth.registration_start(reg_start_req)?;

        let (private_key, reg_finish_req) = AuthClient::registration_finish_req(
            b"root",
            password.as_bytes(),
            &state,
            &reg_start_res,
        )?;
        let (reg_finish_res, _) = admin.auth.registration_finish(reg_finish_req)?;

        let totp = AuthClient::decrypt_totp_mfa(
            reg_finish_res,
            private_key,
            env_name.to_string(),
            "root".into(),
        )?;

        Ok((totp.get_url(), totp.secret))
    }

    pub fn new(name: &str) -> Result<Admin, Box<dyn std::error::Error>> {
        let config: DeploymentEnvConfig = serde_json::from_str(&fs::read_to_string(format!(
            "./.ordinary/environments/{}/config.json",
            name
        ))?)?;

        let serialized = fs::read(format!("./.ordinary/environments/{}/opaque", config.name))?;
        let opaque = match ServerSetup::<DefaultCipherSuite>::deserialize(&serialized) {
            Ok(o) => o,
            Err(e) => return Err(e.to_string().into()),
        };

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(10485760).unwrap();
            env_builder.set_maxdbs(8).unwrap();
            env_builder
                .open(
                    &format!("./.ordinary/environments/{}/data", config.name),
                    saferlmdb::open::Flags::empty(),
                    0o600,
                )
                .unwrap()
        });

        // todo: check for existing keys
        let mut rng = OsRng;
        let signing_key = ed25519_dalek::SigningKey::generate(&mut rng);
        let verifying_key = signing_key.verifying_key();

        let auth = Arc::new(Auth::new(
            "admin".into(),
            AuthConfig {
                refresh_token: RefreshTokenConfig {
                    lifetime: 60 * 60 * 24,
                },
                access_token: AccessTokenConfig {
                    lifetime: 60 * 60 * 24,
                    claims: vec![],
                },
            },
            [0u8; 32], // TODO: replace
            signing_key.to_bytes(),
            verifying_key.to_bytes(),
            [0u8; 32], // TODO: replace
            env.clone(),
            opaque,
        )?);

        Ok(Admin { config, auth, env })
    }

    pub async fn start(&self) -> Result<(), Box<dyn std::error::Error>> {
        let state = Arc::new(server::ServerState {
            auth: self.auth.clone(),
            monitor: Arc::new(Monitor::new(MonitorConfig {}, self.env.clone())?),
            apps: Arc::new(Mutex::new(BTreeMap::new())),
        });

        server::server(state, self.config.port.clone()).await?;

        Ok(())
    }
}
