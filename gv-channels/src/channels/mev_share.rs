use std::time::Duration;

use alloy::signers::local::PrivateKeySigner;
use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

use crate::signing;
use crate::traits::ProtectionChannelProvider;

/// MEV-Share channel (Flashbots matchmaker).
///
/// Allows users to selectively share transaction hints with searchers in
/// exchange for MEV rebates. Provides configurable privacy levels.
pub struct MevShareService {
    client: Client,
    endpoint: String,
    signer: Option<PrivateKeySigner>,
}

impl MevShareService {
    /// Create without a signing key. Requests will be rejected by Flashbots.
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
            signer: None,
        }
    }

    /// Create with a signing key for authenticated MEV-Share requests.
    #[must_use]
    pub fn with_signer(endpoint: String, signer: PrivateKeySigner) -> Self {
        Self {
            client: Client::new(),
            endpoint,
            signer: Some(signer),
        }
    }
}

#[async_trait]
impl ProtectionChannelProvider for MevShareService {
    fn name(&self) -> &'static str {
        "MEV-Share"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::MevShare
    }

    fn chain(&self) -> ChainId {
        ChainId::Ethereum
    }

    fn supports(&self, tx_type: &TransactionType) -> bool {
        matches!(tx_type, TransactionType::Swap | TransactionType::ContractCall)
    }

    fn expected_latency(&self) -> Duration {
        Duration::from_millis(250)
    }

    fn rebate_policy(&self) -> RebatePolicy {
        RebatePolicy::Variable {
            min: 0.1,
            max: 0.9,
        }
    }

    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
        info!(channel = "mev_share", "Submitting protected transaction");

        let tx_hex = format!("0x{}", hex_encode(&tx.inner.data));
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "mev_sendBundle",
            "params": [{
                "txs": [tx_hex],
                "blockNumber": "0x0",
                "minTimestamp": 0,
                "maxTimestamp": 0,
            }],
            "id": 1,
        });

        let body_bytes = serde_json::to_vec(&body)
            .map_err(|e| GvError::Serialization(format!("Failed to serialize body: {e}")))?;

        let mut req = self
            .client
            .post(&self.endpoint)
            .header("Content-Type", "application/json")
            .body(body_bytes.clone());

        if let Some(signer) = &self.signer {
            let sig_header = signing::flashbots_sign(&body_bytes, signer).await?;
            req = req.header("X-Flashbots-Signature", sig_header);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| GvError::Http(format!("MEV-Share request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "mev_share", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "MEV-Share returned status {status}: {text}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse MEV-Share response: {e}")))?;

        if let Some(err) = json.get("error") {
            return Err(GvError::Channel(format!("MEV-Share RPC error: {err}")));
        }

        let bundle_hash = json["result"]
            .as_str()
            .unwrap_or("0x0")
            .to_string();

        info!(channel = "mev_share", %bundle_hash, "Bundle submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(bundle_hash),
            channel_used: ProtectionChannel::MevShare,
            submitted_at: chrono::Utc::now().timestamp(),
            estimated_inclusion_blocks: 2,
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
        let svc = MevShareService::new("https://relay.flashbots.net".into());
        assert_eq!(svc.name(), "MEV-Share");
        assert_eq!(svc.channel(), ProtectionChannel::MevShare);
        assert_eq!(svc.chain(), ChainId::Ethereum);
    }

    #[test]
    fn supports_swap_and_contract_call() {
        let svc = MevShareService::new("https://relay.flashbots.net".into());
        assert!(svc.supports(&TransactionType::Swap));
        assert!(svc.supports(&TransactionType::ContractCall));
        assert!(!svc.supports(&TransactionType::Transfer));
    }
}
