use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::any;
use instant_acme::{
    Account, AuthorizationStatus, Identifier, LetsEncrypt, NewAccount, NewOrder, OrderStatus,
    RetryPolicy,
};
use parking_lot::Mutex;
use rcgen::{CertifiedKey, generate_simple_self_signed};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, mpsc};
use tokio::net::TcpListener;

fn write_certs(
    cert_dir_path: impl AsRef<Path>,
    cert: &[u8],
    key: &[u8],
) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(&cert_dir_path)?;

    let cert_path = cert_dir_path.as_ref().join("crt.pem");
    let key_path = cert_dir_path.as_ref().join("key.pem");

    let mut cert_file = File::create(cert_path)?;
    let mut key_file = File::create(key_path)?;

    cert_file.write_all(cert)?;
    key_file.write_all(key)?;

    Ok(())
}

/// writes crt.pem and key.pem to directory
pub fn generate_self_signed_localhost_certs(
    cert_dir_path: impl AsRef<Path>,
) -> Result<(), Box<dyn Error>> {
    let subject_alt_names = vec!["localhost".to_string()];

    let CertifiedKey { cert, signing_key } = match generate_simple_self_signed(subject_alt_names) {
        Ok(ck) => {
            tracing::info!("generated self-signed localhost cert");
            ck
        }
        Err(err) => {
            tracing::error!("failed to generate self-signed localhost cert");
            return Err(err.into());
        }
    };

    let cert = cert.pem();
    let key = signing_key.serialize_pem();

    write_certs(cert_dir_path, cert.as_bytes(), key.as_bytes())?;

    Ok(())
}

pub async fn provision_staging<'a>(
    domain: String,
    contact: &'a [&str],
    channel: mpsc::Sender<(String, String, oneshot::Sender<()>)>,
    cert_dir_path: impl AsRef<Path>,
) -> Result<(), Box<dyn Error>> {
    tracing::info!(domain, "provisioning staging");

    let (account, _) = Account::builder()?
        .create(
            &NewAccount {
                contact,
                terms_of_service_agreed: true,
                only_return_existing: false,
            },
            LetsEncrypt::Staging.url().to_owned(),
            None,
        )
        .await?;

    provision(domain, account, channel, cert_dir_path).await?;

    Ok(())
}

pub async fn provision_production<'a>(
    domain: String,
    contact: &'a [&str],
    channel: mpsc::Sender<(String, String, oneshot::Sender<()>)>,
    cert_dir_path: impl AsRef<Path>,
) -> Result<(), Box<dyn Error>> {
    tracing::info!(domain, "provisioning staging");

    let (account, credentials) = Account::builder()?
        .create(
            &NewAccount {
                contact,
                terms_of_service_agreed: true,
                only_return_existing: false,
            },
            LetsEncrypt::Production.url().to_owned(),
            None,
        )
        .await?;

    tracing::info!(credentials = serde_json::to_string(&credentials)?);

    provision(domain, account, channel, cert_dir_path).await?;

    Ok(())
}

async fn provision(
    domain: String,
    account: Account,
    channel: mpsc::Sender<(String, String, oneshot::Sender<()>)>,
    cert_dir_path: impl AsRef<Path>,
) -> Result<(), Box<dyn Error>> {
    let domains = [Identifier::Dns(domain)];

    let mut order = account.new_order(&NewOrder::new(&domains)).await?;
    let mut authorizations = order.authorizations();

    while let Some(result) = authorizations.next().await {
        let mut authz = result?;

        match authz.status {
            AuthorizationStatus::Pending => {}
            AuthorizationStatus::Valid => continue,
            _ => todo!(),
        }

        if let Some(mut challenge) = authz.challenge(instant_acme::ChallengeType::Http01) {
            let token = challenge.token.clone();
            let key_auth = challenge.key_authorization().as_str().to_string();

            let (tx, rx) = oneshot::channel();

            channel.send((token, key_auth, tx))?;

            if let Err(err) = rx.recv() {
                tracing::error!(%err);
            }

            challenge.set_ready().await?;
        }
    }

    let status = order.poll_ready(&RetryPolicy::default()).await?;

    if status != OrderStatus::Ready {
        tracing::error!(?status);
        return Err("unexpected order status".into());
    }

    let private_key_pem = order.finalize().await?;
    let cert_chain_pem = order.poll_certificate(&RetryPolicy::default()).await?;

    write_certs(
        cert_dir_path,
        cert_chain_pem.as_bytes(),
        private_key_pem.as_bytes(),
    )?;

    Ok(())
}

pub fn challenge_server(
    channel: mpsc::Receiver<(String, String, oneshot::Sender<()>)>,
    port: Option<u16>,
) -> Result<(), Box<dyn Error>> {
    type ProvisionState = Arc<Mutex<BTreeMap<String, String>>>;

    let provision_state: ProvisionState = Arc::new(Mutex::new(BTreeMap::new()));

    let provision_state_clone = provision_state.clone();

    std::thread::spawn(move || {
        while let Some((token, key_auth, resp)) = channel.iter().next() {
            let mut provision_state = provision_state_clone.lock();

            provision_state.insert(token, key_auth);

            if let Err(err) = resp.send(()) {
                tracing::error!(%err);
            }
        }
    });

    tokio::spawn(async move {
        let provision_service = Router::new()
            .route(
                "/.well-known/acme-challenge/{*token}",
                any(
                    |State(state): State<ProvisionState>,
                     axum::extract::Path(token): axum::extract::Path<String>| async move {
                        let provision_state = state.lock();

                        match provision_state.get(&token) {
                            Some(key_auth) => Ok(key_auth.clone()),
                            None => Err(StatusCode::NOT_FOUND),
                        }
                    },
                ),
            )
            .with_state(provision_state);

        let listener = match TcpListener::bind(format!("0.0.0.0:{}", port.unwrap_or(80))).await {
            Ok(l) => l,
            Err(err) => {
                tracing::error!(%err, "failed to get port for TLS provision");
                return Err(());
            }
        };

        if let Err(err) = axum::serve(listener, provision_service).await {
            tracing::error!(%err);
            return Err(());
        }

        Ok(())
    });

    Ok(())
}
