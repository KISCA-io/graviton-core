use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

use crate::traits::ProtectionChannelProvider;

/// Direct sequencer submission channel (L2 chains).
///
/// Submits transactions directly to an L2 sequencer, bypassing the public
/// mempool. Effective on chains with centralized sequencers (Arbitrum, Base,
/// Optimism) where the sequencer enforces FCFS ordering.
pub struct SequencerService {
    client: Client,
    endpoint: String,
    target_chain: ChainId,
}

impl SequencerService {
    #[must_use]
    pub fn new(endpoint: String, chain: ChainId) -> Self {
        Self {
            client: Client::new(),
            endpoint,
            target_chain: chain,
        }
    }
}

#[async_trait]
impl ProtectionChannelProvider for SequencerService {
    fn name(&self) -> &'static str {
        "Sequencer"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::Sequencer
    }

    fn chain(&self) -> ChainId {
        self.target_chain.clone()
    }

    fn supports(&self, _tx_type: &TransactionType) -> bool {
        true
    }

    fn expected_latency(&self) -> Duration {
        Duration::from_millis(50)
    }

    fn rebate_policy(&self) -> RebatePolicy {
        RebatePolicy::None
    }

    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
        info!(
            channel = "sequencer",
            chain = %self.target_chain,
            "Submitting protected transaction"
        );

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
            .map_err(|e| GvError::Http(format!("Sequencer request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "sequencer", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "Sequencer returned status {status}: {text}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse sequencer response: {e}")))?;

        if let Some(err) = json.get("error") {
            return Err(GvError::Channel(format!("Sequencer RPC error: {err}")));
        }

        let tx_hash = json["result"]
            .as_str()
            .unwrap_or("0x0")
            .to_string();

        info!(channel = "sequencer", chain = %self.target_chain, %tx_hash, "Transaction submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(tx_hash),
            channel_used: ProtectionChannel::Sequencer,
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
        let svc = SequencerService::new("https://arb1.arbitrum.io/rpc".into(), ChainId::Arbitrum);
        assert_eq!(svc.name(), "Sequencer");
        assert_eq!(svc.channel(), ProtectionChannel::Sequencer);
        assert_eq!(svc.chain(), ChainId::Arbitrum);
    }

    #[test]
    fn configurable_chain() {
        let svc = SequencerService::new("https://mainnet.base.org".into(), ChainId::Base);
        assert_eq!(svc.chain(), ChainId::Base);
    }

    #[test]
    fn very_low_latency() {
        let svc = SequencerService::new("https://arb1.arbitrum.io/rpc".into(), ChainId::Arbitrum);
        assert_eq!(svc.expected_latency(), Duration::from_millis(50));
    }
}
