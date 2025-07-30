use cbwaw::{Auth, AuthClient};
use serde::{Deserialize, Serialize};
use stewball::saferlmdb::{self, EnvBuilder, Environment};

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;

#[cfg(feature = "client")]
mod client;
mod server;

pub use crate::server::SecurityMode;

#[cfg(feature = "client")]
pub use client::AdminClient;

#[cfg(feature = "server")]
pub struct Admin {
    auth: Arc<Auth>,
    _env: Arc<Environment>,
    config: DeploymentEnvConfig,
}

#[cfg(feature = "server")]
#[derive(Deserialize, Serialize)]
pub struct DeploymentEnvConfig {
    env_name: String,
    port: String,
}

#[cfg(feature = "server")]
impl Admin {
    pub fn init(
        env_name: &str,
        port: &str,
        password: &str,
    ) -> Result<(String, Vec<u8>), Box<dyn std::error::Error>> {
        let config = DeploymentEnvConfig {
            env_name: env_name.to_string(),
            port: port.to_string(),
        };
        let config_file = serde_json::to_string(&config)?;

        // todo: pass in the root for all these directories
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

    pub fn new(env_name: &str) -> Result<Admin, Box<dyn std::error::Error>> {
        let config: DeploymentEnvConfig = serde_json::from_str(&fs::read_to_string(format!(
            "./.ordinary/environments/{}/config.json",
            env_name
        ))?)?;

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(16384 * 2560).unwrap();
            env_builder.set_maxdbs(10).unwrap();
            env_builder
                .open(
                    &format!("./.ordinary/environments/{}/data", config.env_name),
                    saferlmdb::open::Flags::empty(),
                    0o600,
                )
                .unwrap()
        });

        let auth = Arc::new(Auth::new(
            "admin".into(),
            None,
            [0u8; 32], // TODO: replace
            env.clone(),
        )?);

        Ok(Admin {
            config,
            auth,
            _env: env,
        })
    }

    pub async fn start<P>(
        &self,
        mode: SecurityMode<P>,
        secure_cookies: bool,
    ) -> Result<(), Box<dyn std::error::Error>>
    where
        P: AsRef<Path>,
    {
        let state = Arc::new(server::ServerState {
            secure: if let SecurityMode::Insecure = mode {
                false
            } else {
                true
            },
            secure_cookies,
            auth: self.auth.clone(),
            apps: Arc::new(Mutex::new(BTreeMap::new())),
            dbs: Arc::new(Mutex::new(BTreeMap::new())),
            env_name: self.config.env_name.clone(),
        });

        server::server(state, self.config.port.clone(), mode).await?;

        Ok(())
    }
}
