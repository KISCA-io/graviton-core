use async_trait::async_trait;
use gv_types::builder::{BuilderResult, Bundle};
use gv_types::{GvError, GvResult};
use tracing::{error, info};

use crate::rpc;
use crate::traits::BuilderProvider;

const BUILDERNET_ENDPOINT: &str = "https://rpc.bdn.run";

/// `BuilderNet` TEE-based builder — no searcher-builder collusion possible.
pub struct BuilderNetTee {
    client: reqwest::Client,
}

impl BuilderNetTee {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for BuilderNetTee {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BuilderProvider for BuilderNetTee {
    fn name(&self) -> &'static str {
        "BuilderNet (TEE)"
    }

    fn market_share(&self) -> f64 {
        0.05
    }

    fn supports_tee(&self) -> bool {
        true
    }

    async fn submit_bundle(&self, bundle: &Bundle) -> GvResult<BuilderResult> {
        info!(
            builder = "BuilderNet",
            target_block = bundle.target_block,
            tip = %bundle.tip,
            "submitting bundle to TEE builder"
        );

        let txs: Vec<String> = bundle.transactions.iter().map(ToString::to_string).collect();
        let payload = rpc::build_send_bundle_payload(&txs, bundle.target_block);

        let response = self
            .client
            .post(BUILDERNET_ENDPOINT)
            .json(&payload)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("BuilderNet: {e}")))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| GvError::Http(format!("BuilderNet: failed to read body: {e}")))?;

        if !status.is_success() {
            error!(builder = "BuilderNet", %status, %body, "HTTP error");
            return Err(GvError::Http(format!(
                "BuilderNet: HTTP {status}: {body}"
            )));
        }

        let bundle_hash = rpc::parse_bundle_response("BuilderNet", &body)?;

        info!(builder = "BuilderNet", %bundle_hash, "bundle accepted");

        Ok(BuilderResult {
            builder_name: "BuilderNet (TEE)".to_string(),
            included: false,
            block_number: None,
            tip_paid: bundle.tip,
        })
    }

    async fn health(&self) -> GvResult<bool> {
        Ok(true)
    }
}
