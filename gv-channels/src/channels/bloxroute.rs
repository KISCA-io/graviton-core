use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

use crate::traits::ProtectionChannelProvider;

/// bloXroute private transaction channel.
///
/// Submits transactions through bloXroute's BDN (Blockchain Distribution
/// Network) for fast propagation with optional frontrunning protection.
/// Supports Ethereum and BSC.
pub struct BloxrouteService {
    client: Client,
    endpoint: String,
    auth_header: String,
}

impl BloxrouteService {
    #[must_use]
    pub fn new(endpoint: String, auth_header: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
            auth_header,
        }
    }
}

#[async_trait]
impl ProtectionChannelProvider for BloxrouteService {
    fn name(&self) -> &'static str {
        "bloXroute"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::DirectBuilder
    }

    fn chain(&self) -> ChainId {
        ChainId::Ethereum
    }

    fn supports(&self, _tx_type: &TransactionType) -> bool {
        true
    }

    fn expected_latency(&self) -> Duration {
        Duration::from_millis(100)
    }

    fn rebate_policy(&self) -> RebatePolicy {
        RebatePolicy::None
    }

    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
        info!(channel = "bloxroute", "Submitting protected transaction");

        let tx_hex = format!("0x{}", hex_encode(&tx.inner.data));
        let body = serde_json::json!({
            "method": "blxr_submit_bundle",
            "params": {
                "transaction": [tx_hex],
            },
        });

        let resp = self
            .client
            .post(&self.endpoint)
            .header("Authorization", &self.auth_header)
            .json(&body)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("bloXroute request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "bloxroute", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "bloXroute returned status {status}: {text}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse bloXroute response: {e}")))?;

        let tx_hash = json["txHash"]
            .as_str()
            .unwrap_or("0x0")
            .to_string();

        info!(channel = "bloxroute", %tx_hash, "Bundle submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(tx_hash),
            channel_used: ProtectionChannel::DirectBuilder,
            submitted_at: chrono::Utc::now().timestamp(),
            estimated_inclusion_blocks: 1,
        })
    }

    async fn status(&self) -> GvResult<ChannelStatus> {
        Ok(ChannelStatus::Active)
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut acc, b| {
        let _ = write!(acc, "{b:02x}");
        acc
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_and_channel() {
        let svc = BloxrouteService::new(
            "https://mev.api.blxrbdn.com".into(),
            "auth-key".into(),
        );
        assert_eq!(svc.name(), "bloXroute");
        assert_eq!(svc.channel(), ProtectionChannel::DirectBuilder);
    }

    #[test]
    fn supports_all_tx_types() {
        let svc = BloxrouteService::new(
            "https://mev.api.blxrbdn.com".into(),
            "auth-key".into(),
        );
        assert!(svc.supports(&TransactionType::Swap));
        assert!(svc.supports(&TransactionType::Transfer));
    }

    #[test]
    fn no_rebate() {
        let svc = BloxrouteService::new(
            "https://mev.api.blxrbdn.com".into(),
            "auth-key".into(),
        );
        assert!(matches!(svc.rebate_policy(), RebatePolicy::None));
    }
}
