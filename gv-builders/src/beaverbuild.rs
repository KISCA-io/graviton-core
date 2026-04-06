use async_trait::async_trait;
use gv_types::builder::{BuilderResult, Bundle};
use gv_types::{GvError, GvResult};
use tracing::{error, info};

use crate::rpc;
use crate::traits::BuilderProvider;

const BEAVERBUILD_ENDPOINT: &str = "https://rpc.beaverbuild.org";

/// Beaverbuild block builder.
pub struct BeaverbuildBuilder {
    client: reqwest::Client,
}

impl BeaverbuildBuilder {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for BeaverbuildBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BuilderProvider for BeaverbuildBuilder {
    fn name(&self) -> &'static str {
        "Beaverbuild"
    }

    fn market_share(&self) -> f64 {
        0.15
    }

    fn supports_tee(&self) -> bool {
        false
    }

    async fn submit_bundle(&self, bundle: &Bundle) -> GvResult<BuilderResult> {
        info!(
            builder = "Beaverbuild",
            target_block = bundle.target_block,
            tip = %bundle.tip,
            "submitting bundle"
        );

        let txs: Vec<String> = bundle.transactions.iter().map(ToString::to_string).collect();
        let payload = rpc::build_send_bundle_payload(&txs, bundle.target_block);

        let response = self
            .client
            .post(BEAVERBUILD_ENDPOINT)
            .json(&payload)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("Beaverbuild: {e}")))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| GvError::Http(format!("Beaverbuild: failed to read body: {e}")))?;

        if !status.is_success() {
            error!(builder = "Beaverbuild", %status, %body, "HTTP error");
            return Err(GvError::Http(format!(
                "Beaverbuild: HTTP {status}: {body}"
            )));
        }

        let bundle_hash = rpc::parse_bundle_response("Beaverbuild", &body)?;

        info!(builder = "Beaverbuild", %bundle_hash, "bundle accepted");

        Ok(BuilderResult {
            builder_name: "Beaverbuild".to_string(),
            included: false,
            block_number: None,
            tip_paid: bundle.tip,
        })
    }

    async fn health(&self) -> GvResult<bool> {
        Ok(true)
    }
}
