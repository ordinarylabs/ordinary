// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::ComponentRunStates;
use super::ordinary::host::accounts::Host;
use crate::OrdinaryFunction;
use bytes::Bytes;
use wasmtime::bail;

#[allow(clippy::unused_async_trait_impl)]
impl Host for ComponentRunStates {
    async fn raw_set_claims(
        &mut self,
        account: String,
        claims: Vec<u8>,
    ) -> wasmtime::Result<Result<(), String>> {
        if !self.can_set_claims {
            bail!("function does not have permissions to set claims");
        }

        let claims = match OrdinaryFunction::normalize_from(
            &self.ffi,
            Bytes::copy_from_slice(claims.as_ref()),
            &self.claims,
        ) {
            Ok(c) => c,
            Err(err) => return Ok(Err(err.to_string())),
        };

        match flexbuffers::Reader::get_root(claims.as_ref()) {
            Ok(root) => {
                let account = account.as_bytes();
                let src_claims = root.as_vector();

                let mut builder =
                    flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);

                let mut claims_builder = builder.start_vector();

                // gap for system claims
                let system_claims_gap = claims_builder.start_vector();
                system_claims_gap.end_vector();

                for claim in &self.auth.config.access_token.claims {
                    if let Err(err) = claim.kind.copy_to(
                        &src_claims.idx(claim.idx as usize - 1),
                        &mut claims_builder,
                        None,
                    ) {
                        tracing::error!(%err);
                        return Ok(Err(err.to_string()));
                    }
                }

                claims_builder.end_vector();

                Ok(self
                    .auth
                    .set_claims(account, builder.view())
                    .map_err(|err| err.to_string()))
            }
            Err(err) => Ok(Err(err.to_string())),
        }
    }
}
