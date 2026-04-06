use async_trait::async_trait;
use gv_types::builder::{BuilderResult, Bundle};
use gv_types::{GvError, GvResult};
use tracing::{error, info};

use crate::rpc;
use crate::traits::BuilderProvider;

const FLASHBOTS_ENDPOINT: &str = "https://relay.flashbots.net";

/// Flashbots builder — submits bundles via `eth_sendBundle`.
///
/// The `X-Flashbots-Signature` header requires `<address>:<keccak256(payload)>`
/// signed by a searcher private key.  The current implementation formats the
/// header with a zeroed placeholder.  Wire a real signer (e.g. via `alloy`)
/// before going to mainnet.
pub struct FlashbotsBuilder {
    client: reqwest::Client,
}

impl FlashbotsBuilder {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for FlashbotsBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BuilderProvider for FlashbotsBuilder {
    fn name(&self) -> &'static str {
        "Flashbots"
    }

    fn market_share(&self) -> f64 {
        0.20
    }

    fn supports_tee(&self) -> bool {
        false
    }

    async fn submit_bundle(&self, bundle: &Bundle) -> GvResult<BuilderResult> {
        info!(
            builder = "Flashbots",
            target_block = bundle.target_block,
            tip = %bundle.tip,
            "submitting bundle via eth_sendBundle"
        );

        let txs: Vec<String> = bundle.transactions.iter().map(ToString::to_string).collect();
        let payload = rpc::build_send_bundle_payload(&txs, bundle.target_block);

        // TODO(signing): Replace placeholder with real keccak256 + secp256k1
        // signature of `payload` using the searcher private key.
        let signature_header = format!(
            "0x{:040x}:0x{:0130x}",
            0_u128, // placeholder address
            0_u128, // placeholder signature
        );

        let response = self
            .client
            .post(FLASHBOTS_ENDPOINT)
            .header("X-Flashbots-Signature", &signature_header)
            .json(&payload)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("Flashbots: {e}")))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| GvError::Http(format!("Flashbots: failed to read body: {e}")))?;

        if !status.is_success() {
            error!(builder = "Flashbots", %status, %body, "HTTP error");
            return Err(GvError::Http(format!(
                "Flashbots: HTTP {status}: {body}"
            )));
        }

        let bundle_hash = rpc::parse_bundle_response("Flashbots", &body)?;

        info!(builder = "Flashbots", %bundle_hash, "bundle accepted");

        Ok(BuilderResult {
            builder_name: "Flashbots".to_string(),
            included: false,
            block_number: None,
            tip_paid: bundle.tip,
        })
    }

    async fn health(&self) -> GvResult<bool> {
        Ok(true)
    }
}
