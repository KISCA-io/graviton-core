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

/// Flashbots Protect RPC channel (Ethereum mainnet).
///
/// Submits transactions to Flashbots' private transaction pool, bypassing the
/// public mempool to prevent frontrunning and sandwich attacks. Supports MEV
/// rebates through backrun revenue sharing.
pub struct FlashbotsService {
    client: Client,
    endpoint: String,
    signer: Option<PrivateKeySigner>,
}

impl FlashbotsService {
    /// Create without a signing key. Requests will be rejected by Flashbots.
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
            signer: None,
        }
    }

    /// Create with a signing key for authenticated Flashbots requests.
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
impl ProtectionChannelProvider for FlashbotsService {
    fn name(&self) -> &'static str {
        "Flashbots Protect"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::Flashbots
    }

    fn chain(&self) -> ChainId {
        ChainId::Ethereum
    }

    fn supports(&self, _tx_type: &TransactionType) -> bool {
        true
    }

    fn expected_latency(&self) -> Duration {
        Duration::from_millis(200)
    }

    fn rebate_policy(&self) -> RebatePolicy {
        RebatePolicy::Variable {
            min: 0.0,
            max: 0.9,
        }
    }

    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
        info!(channel = "flashbots", "Submitting protected transaction");

        let tx_hex = format!("0x{}", hex_encode(&tx.inner.data));
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "eth_sendPrivateTransaction",
            "params": [{
                "tx": tx_hex,
                "maxBlockNumber": "0x0",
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
            .map_err(|e| GvError::Http(format!("Flashbots request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "flashbots", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "Flashbots returned status {status}: {text}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse Flashbots response: {e}")))?;

        if let Some(err) = json.get("error") {
            return Err(GvError::Channel(format!("Flashbots RPC error: {err}")));
        }

        let tx_hash = json["result"]
            .as_str()
            .unwrap_or("0x0")
            .to_string();

        info!(channel = "flashbots", %tx_hash, "Transaction submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(tx_hash),
            channel_used: ProtectionChannel::Flashbots,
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

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_and_channel() {
        let svc = FlashbotsService::new("https://rpc.flashbots.net".into());
        assert_eq!(svc.name(), "Flashbots Protect");
        assert_eq!(svc.channel(), ProtectionChannel::Flashbots);
    }

    #[test]
    fn chain_is_ethereum() {
        let svc = FlashbotsService::new("https://rpc.flashbots.net".into());
        assert_eq!(svc.chain(), ChainId::Ethereum);
    }

    #[test]
    fn supports_all_tx_types() {
        let svc = FlashbotsService::new("https://rpc.flashbots.net".into());
        assert!(svc.supports(&TransactionType::Swap));
        assert!(svc.supports(&TransactionType::Transfer));
        assert!(svc.supports(&TransactionType::ContractCall));
        assert!(svc.supports(&TransactionType::Other));
    }

    #[test]
    fn expected_latency_200ms() {
        let svc = FlashbotsService::new("https://rpc.flashbots.net".into());
        assert_eq!(svc.expected_latency(), Duration::from_millis(200));
    }

    #[test]
    fn rebate_policy_variable() {
        let svc = FlashbotsService::new("https://rpc.flashbots.net".into());
        assert!(matches!(svc.rebate_policy(), RebatePolicy::Variable { .. }));
    }

    #[tokio::test]
    async fn status_returns_active() {
        let svc = FlashbotsService::new("https://rpc.flashbots.net".into());
        assert_eq!(svc.status().await.unwrap(), ChannelStatus::Active);
    }

    #[test]
    fn hex_encode_works() {
        assert_eq!(hex_encode(&[0x01, 0x02, 0xff]), "0102ff");
        assert_eq!(hex_encode(&[]), "");
    }
}
