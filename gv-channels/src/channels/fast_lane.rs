use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

use crate::traits::ProtectionChannelProvider;

/// `FastLane` channel (Polygon).
///
/// Uses Polygon's `FastLane` protocol for MEV protection via priority ordering
/// auctions. Validators run `FastLane` to offer protected transaction inclusion.
pub struct FastLaneService {
    client: Client,
    endpoint: String,
}

impl FastLaneService {
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
        }
    }
}

#[async_trait]
impl ProtectionChannelProvider for FastLaneService {
    fn name(&self) -> &'static str {
        "FastLane"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::FastLane
    }

    fn chain(&self) -> ChainId {
        ChainId::Polygon
    }

    fn supports(&self, _tx_type: &TransactionType) -> bool {
        true
    }

    fn expected_latency(&self) -> Duration {
        Duration::from_millis(100)
    }

    fn rebate_policy(&self) -> RebatePolicy {
        RebatePolicy::Variable {
            min: 0.0,
            max: 0.5,
        }
    }

    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
        info!(channel = "fast_lane", "Submitting protected transaction");

        let tx_hex = format!("0x{}", hex_encode(&tx.inner.data));
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "eth_sendRawTransaction",
            "params": [tx_hex],
            "id": 1,
        });

        let resp = self
            .client
            .post(&self.endpoint)
            .json(&body)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("FastLane request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "fast_lane", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "FastLane returned status {status}: {text}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse FastLane response: {e}")))?;

        if let Some(err) = json.get("error") {
            return Err(GvError::Channel(format!("FastLane RPC error: {err}")));
        }

        let tx_hash = json["result"]
            .as_str()
            .unwrap_or("0x0")
            .to_string();

        info!(channel = "fast_lane", %tx_hash, "Transaction submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(tx_hash),
            channel_used: ProtectionChannel::FastLane,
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
        let svc = FastLaneService::new("https://fastlane.polygon.io".into());
        assert_eq!(svc.name(), "FastLane");
        assert_eq!(svc.channel(), ProtectionChannel::FastLane);
        assert_eq!(svc.chain(), ChainId::Polygon);
    }

    #[test]
    fn rebate_policy_variable() {
        let svc = FastLaneService::new("https://fastlane.polygon.io".into());
        assert!(matches!(svc.rebate_policy(), RebatePolicy::Variable { .. }));
    }
}
