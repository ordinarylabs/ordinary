// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub use openidconnect::{CsrfToken, Nonce, PkceCodeVerifier, reqwest};

use anyhow::bail;
use openidconnect::{
    AccessTokenHash, AuthorizationCode, ClientId, ClientSecret, IssuerUrl, OAuth2TokenResponse,
    PkceCodeChallenge, RedirectUrl, TokenResponse,
    core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata},
    url::Url,
};

pub async fn connect_start(
    http_client: &reqwest::Client,
    issuer_url: String,
    client_id: String,
    client_secret: Option<String>,
    redirect_url: String,
) -> anyhow::Result<(Url, CsrfToken, PkceCodeVerifier, Nonce)> {
    // todo: cache provider metadata per-issuer-url
    let provider_metadata =
        CoreProviderMetadata::discover_async(IssuerUrl::new(issuer_url)?, http_client).await?;

    let oidc_client = CoreClient::from_provider_metadata(
        provider_metadata,
        ClientId::new(client_id),
        client_secret.map(ClientSecret::new),
    )
    .set_redirect_uri(RedirectUrl::new(redirect_url)?);

    let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();

    let (auth_url, csrf_token, nonce) = oidc_client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .set_pkce_challenge(pkce_challenge)
        .url();

    Ok((auth_url, csrf_token, pkce_verifier, nonce))
}

#[expect(clippy::too_many_arguments)]
pub async fn connect_finish(
    http_client: &reqwest::Client,
    issuer_url: String,
    client_id: String,
    client_secret: Option<String>,
    redirect_url: String,
    code: String,
    state: String,
    csrf_token: CsrfToken,
    pkce_verifier: PkceCodeVerifier,
    nonce: Nonce,
) -> anyhow::Result<String> {
    // todo: cache provider metadata per-issuer-url
    let provider_metadata =
        CoreProviderMetadata::discover_async(IssuerUrl::new(issuer_url)?, http_client).await?;

    if csrf_token.secret() != CsrfToken::new(state).secret() {
        bail!("failed CSRF check");
    }

    let oidc_client = CoreClient::from_provider_metadata(
        provider_metadata,
        ClientId::new(client_id),
        client_secret.map(ClientSecret::new),
    )
    .set_redirect_uri(RedirectUrl::new(redirect_url)?);

    let token_response = oidc_client
        .exchange_code(AuthorizationCode::new(code))?
        .set_pkce_verifier(pkce_verifier)
        .request_async(http_client)
        .await?;

    let Some(id_token) = token_response.id_token() else {
        bail!("provider did not return an ID token");
    };
    let id_token_verifier = oidc_client.id_token_verifier();

    let claims = id_token.claims(&id_token_verifier, &nonce)?;

    if let Some(expected_access_token_hash) = claims.access_token_hash() {
        let actual_access_token_hash = AccessTokenHash::from_token(
            token_response.access_token(),
            id_token.signing_alg()?,
            id_token.signing_key(&id_token_verifier)?,
        )?;

        if actual_access_token_hash != *expected_access_token_hash {
            bail!("invalid access token");
        }
    }

    let sub = claims.subject().to_string();

    Ok(format!("o{sub}"))
}

pub fn http_client() -> anyhow::Result<reqwest::Client> {
    let http_client = reqwest::ClientBuilder::new()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;

    Ok(http_client)
}
