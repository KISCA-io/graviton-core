use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use reqwest::Client;
use tracing::info;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

use crate::traits::ProtectionChannelProvider;

/// Jito bundle channel (Solana).
///
/// Submits transaction bundles to Jito's block engine on Solana, providing
/// atomic execution guarantees and MEV protection for Solana transactions.
pub struct JitoService {
    client: Client,
    endpoint: String,
}

impl JitoService {
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
        }
    }
}

#[async_trait]
impl ProtectionChannelProvider for JitoService {
    fn name(&self) -> &'static str {
        "Jito"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::Jito
    }

    fn chain(&self) -> ChainId {
        ChainId::Solana
    }

    fn supports(&self, _tx_type: &TransactionType) -> bool {
        true
    }

    fn expected_latency(&self) -> Duration {
        Duration::from_millis(400)
    }

    fn rebate_policy(&self) -> RebatePolicy {
        RebatePolicy::None
    }

    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
        info!(channel = "jito", "Submitting protected transaction");

        // Jito expects base64-encoded transactions in the bundle array.
        let tx_b64 = base64::engine::general_purpose::STANDARD.encode(&tx.inner.data);

        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "sendBundle",
            "params": [[tx_b64]],
            "id": 1,
        });

        let url = format!("{}/api/v1/bundles", self.endpoint.trim_end_matches('/'));

        let resp = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("Jito request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "jito", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "Jito returned status {status}: {text}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse Jito response: {e}")))?;

        if let Some(err) = json.get("error") {
            return Err(GvError::Channel(format!("Jito RPC error: {err}")));
        }

        let bundle_id = json["result"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();

        info!(channel = "jito", %bundle_id, "Bundle submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(bundle_id),
            channel_used: ProtectionChannel::Jito,
            submitted_at: chrono::Utc::now().timestamp(),
            estimated_inclusion_blocks: 1,
        })
    }

    async fn status(&self) -> GvResult<ChannelStatus> {
        Ok(ChannelStatus::Active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_and_channel() {
        let svc = JitoService::new("https://mainnet.block-engine.jito.wtf".into());
        assert_eq!(svc.name(), "Jito");
        assert_eq!(svc.channel(), ProtectionChannel::Jito);
        assert_eq!(svc.chain(), ChainId::Solana);
    }

    #[test]
    fn supports_all_tx_types() {
        let svc = JitoService::new("https://mainnet.block-engine.jito.wtf".into());
        assert!(svc.supports(&TransactionType::Swap));
        assert!(svc.supports(&TransactionType::Transfer));
    }

    #[tokio::test]
    async fn status_returns_active() {
        let svc = JitoService::new("https://mainnet.block-engine.jito.wtf".into());
        assert_eq!(svc.status().await.unwrap(), ChannelStatus::Active);
    }
}
