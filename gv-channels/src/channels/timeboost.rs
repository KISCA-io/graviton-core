use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

use crate::traits::ProtectionChannelProvider;

/// Timeboost channel (Arbitrum).
///
/// Uses Arbitrum's Timeboost mechanism for priority ordering via sealed-bid
/// auctions. Provides MEV protection through fair ordering and auction-based
/// priority access.
pub struct TimeboostService {
    client: Client,
    endpoint: String,
}

impl TimeboostService {
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
        }
    }
}

#[async_trait]
impl ProtectionChannelProvider for TimeboostService {
    fn name(&self) -> &'static str {
        "Timeboost"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::Timeboost
    }

    fn chain(&self) -> ChainId {
        ChainId::Arbitrum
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
        info!(channel = "timeboost", "Submitting protected transaction");

        let tx_hex = format!("0x{}", hex_encode(&tx.inner.data));
        // Timeboost uses a REST submission with a bid amount and the raw tx.
        let body = serde_json::json!({
            "transaction": tx_hex,
            "bidAmount": "0",
        });

        let url = format!("{}/api/v1/submit", self.endpoint.trim_end_matches('/'));

        let resp = self
            .client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("Timeboost request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "timeboost", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "Timeboost returned status {status}: {text}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse Timeboost response: {e}")))?;

        let tx_hash = json["txHash"]
            .as_str()
            .or_else(|| json["result"].as_str())
            .unwrap_or("0x0")
            .to_string();

        info!(channel = "timeboost", %tx_hash, "Transaction submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(tx_hash),
            channel_used: ProtectionChannel::Timeboost,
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
        let svc = TimeboostService::new("https://arb-timeboost.example.com".into());
        assert_eq!(svc.name(), "Timeboost");
        assert_eq!(svc.channel(), ProtectionChannel::Timeboost);
        assert_eq!(svc.chain(), ChainId::Arbitrum);
    }

    #[test]
    fn low_latency() {
        let svc = TimeboostService::new("https://arb-timeboost.example.com".into());
        assert_eq!(svc.expected_latency(), Duration::from_millis(100));
    }
}
