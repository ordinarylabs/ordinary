use cbwaw::{
    AccessToken, Auth, AuthClient, AuthConfig, DefaultCipherSuite, OsRng, RefreshToken, ServerSetup,
};
use insightful::{Monitor, MonitorConfig};
use notatype::Kind;
use serde::{Deserialize, Serialize};
use stewball::saferlmdb::{self, EnvBuilder, Environment};

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;

mod server;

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
    ) -> Result<String, Box<dyn std::error::Error>> {
        let config = DeploymentEnvConfig {
            name: env_name.to_string(),
            port: port.to_string(),
        };
        let config_file = toml::to_string(&config)?;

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
            format!("./.ordinary/environments/{}/Config.toml", env_name),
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
        let reg_finish_res = admin.auth.registration_finish(reg_finish_req)?;

        let qr_code = AuthClient::decrypt_totp_mfa_qr(
            reg_finish_res,
            private_key,
            env_name.to_string(),
            "root".into(),
        )?;

        Ok(qr_code)
    }

    pub fn new(name: &str) -> Result<Admin, Box<dyn std::error::Error>> {
        let config: DeploymentEnvConfig = toml::from_str(&fs::read_to_string(format!(
            "./.ordinary/environments/{}/Config.toml",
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
            env_builder.set_maxdbs(7).unwrap();
            env_builder
                .open(
                    &format!("./.ordinary/environments/{}/data", config.name),
                    saferlmdb::open::Flags::empty(),
                    0o600,
                )
                .unwrap()
        });

        let (tx, _) = flume::unbounded();

        let auth = Arc::new(Auth::new(
            "admin".into(),
            AuthConfig {
                refresh_token: RefreshToken {
                    lifetime: 60 * 60 * 24,
                },
                access_token: AccessToken {
                    lifetime: 60 * 60 * 24,
                    definition: Kind::Bool,
                },
            },
            b"TODO: replace",
            [0u8; 32], // TODO: replace
            env.clone(),
            opaque,
            tx,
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

pub struct AdminClient {}

impl AdminClient {
    pub async fn login(
        domain: &String,
        username: &String,
        password: &String,
        mfa_code: &String,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let client = reqwest::Client::new();

        let (state, login_start_req) =
            AuthClient::login_start_req(username.as_bytes(), password.as_bytes())?;
        let login_start_res = client
            // todo: determine how to manage HTTPS vs not.
            // todo: can probably have a flag in the client/config.toml
            .put(format!("http://{domain}/login_start"))
            .body(login_start_req)
            .send()
            .await?
            .bytes()
            .await?;

        let (login_finish_req, session_key) = AuthClient::login_finish_req(
            username.as_bytes(),
            password.as_bytes(),
            mfa_code.clone(),
            &state,
            &login_start_res,
        )?;
        let login_finish_res = client
            .put(format!("http://{domain}/login_finish"))
            .body(login_finish_req)
            .send()
            .await?
            .bytes()
            .await?;

        let refresh_token = AuthClient::decrypt_token(login_finish_res, &session_key)?;

        fs::create_dir_all(format!("./.ordinary/clients/{}", domain))?;
        fs::write(
            format!("./.ordinary/clients/{}/refresh_token", domain),
            refresh_token,
        )?;

        Ok(())
    }

    pub fn deploy_req() {}

    pub fn kill_req() {}

    pub fn install_req() {}

    pub fn upload_req() {}

    pub fn erase_req() {}
}
