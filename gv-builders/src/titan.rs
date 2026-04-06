use async_trait::async_trait;
use gv_types::builder::{BuilderResult, Bundle};
use gv_types::{GvError, GvResult};
use tracing::{error, info};

use crate::rpc;
use crate::traits::BuilderProvider;

const TITAN_ENDPOINT: &str = "https://rpc.titanbuilder.xyz";

/// Titan builder — ~50% block-building market share.
pub struct TitanBuilder {
    client: reqwest::Client,
}

impl TitanBuilder {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for TitanBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BuilderProvider for TitanBuilder {
    fn name(&self) -> &'static str {
        "Titan"
    }

    fn market_share(&self) -> f64 {
        0.50
    }

    fn supports_tee(&self) -> bool {
        false
    }

    async fn submit_bundle(&self, bundle: &Bundle) -> GvResult<BuilderResult> {
        info!(
            builder = "Titan",
            target_block = bundle.target_block,
            tip = %bundle.tip,
            "submitting bundle"
        );

        let txs: Vec<String> = bundle.transactions.iter().map(ToString::to_string).collect();
        let payload = rpc::build_send_bundle_payload(&txs, bundle.target_block);

        let response = self
            .client
            .post(TITAN_ENDPOINT)
            .json(&payload)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("Titan: {e}")))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| GvError::Http(format!("Titan: failed to read body: {e}")))?;

        if !status.is_success() {
            error!(builder = "Titan", %status, %body, "HTTP error");
            return Err(GvError::Http(format!("Titan: HTTP {status}: {body}")));
        }

        let bundle_hash = rpc::parse_bundle_response("Titan", &body)?;

        info!(builder = "Titan", %bundle_hash, "bundle accepted");

        Ok(BuilderResult {
            builder_name: "Titan".to_string(),
            included: false,
            block_number: None,
            tip_paid: bundle.tip,
        })
    }

    async fn health(&self) -> GvResult<bool> {
        Ok(true)
    }
}
