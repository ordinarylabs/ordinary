// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::{Error, bail};
use hickory_resolver::TokioResolver;

pub fn resolver() -> anyhow::Result<TokioResolver> {
    Ok(TokioResolver::builder_tokio()?.build()?)
}

pub async fn custom_domain_lookup(
    resolver: &TokioResolver,
    domain: &str,
    custom: &str,
) -> Result<Result<(), Error>, Error> {
    let query = format!("{custom}.");
    tracing::info!(%query);

    let mut is_valid = false;

    match resolver.txt_lookup(query).await {
        Ok(txt_records) => {
            'outer: for record in txt_records.answers() {
                if let Some(txt_domain) = record.data.to_string().strip_prefix("ordinary=") {
                    for txt_domain in txt_domain.split(',') {
                        if txt_domain == domain {
                            is_valid = true;
                            break 'outer;
                        }
                    }
                }
            }
        }
        Err(err) => {
            tracing::error!(%err, file = %file!(), line = %line!(), "no TXT");
            bail!(err);
        }
    }

    Ok(if is_valid {
        tracing::info!("valid");
        Ok(())
    } else {
        tracing::error!(file = %file!(), line = %line!(), "invalid");
        bail!(
            "could not find DNS TXT record ordinary={domain} on {custom}. you may need to wait a bit or double check that it was configured properly.",
        );
    })
}
