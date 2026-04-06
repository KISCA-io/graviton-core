use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

use crate::traits::ProtectionChannelProvider;

/// `UniswapX` intent-based channel.
///
/// Routes swap transactions through `UniswapX`'s off-chain order system where
/// fillers compete to provide the best execution price. Provides implicit MEV
/// protection through competition-driven execution.
pub struct UniswapXService {
    client: Client,
    endpoint: String,
}

impl UniswapXService {
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
        }
    }
}

#[async_trait]
impl ProtectionChannelProvider for UniswapXService {
    fn name(&self) -> &'static str {
        "UniswapX"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::UniswapX
    }

    fn chain(&self) -> ChainId {
        ChainId::Ethereum
    }

    fn supports(&self, tx_type: &TransactionType) -> bool {
        matches!(tx_type, TransactionType::Swap)
    }

    fn expected_latency(&self) -> Duration {
        Duration::from_millis(500)
    }

    fn rebate_policy(&self) -> RebatePolicy {
        RebatePolicy::None
    }

    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
        info!(channel = "uniswapx", "Submitting protected transaction");

        // TODO: In production, `tx.inner.data` would contain a signed EIP-712
        // order struct. Here we pass the raw bytes as the encoded order and a
        // placeholder signature.
        let body = serde_json::json!({
            "encodedOrder": format!("0x{}", hex_encode(&tx.inner.data)),
            "signature": format!("0x{}", hex_encode(&tx.inner.data)),
            "chainId": tx.inner.chain.chain_id_number(),
        });

        let resp = self
            .client
            .post(&self.endpoint)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("UniswapX request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "uniswapx", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "UniswapX returned status {status}: {text}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse UniswapX response: {e}")))?;

        let order_hash = json["orderHash"]
            .as_str()
            .unwrap_or("0x0")
            .to_string();

        info!(channel = "uniswapx", %order_hash, "Order submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(order_hash),
            channel_used: ProtectionChannel::UniswapX,
            submitted_at: chrono::Utc::now().timestamp(),
            estimated_inclusion_blocks: 3,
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
        let svc = UniswapXService::new("https://api.uniswap.org/v2/order".into());
        assert_eq!(svc.name(), "UniswapX");
        assert_eq!(svc.channel(), ProtectionChannel::UniswapX);
    }

    #[test]
    fn supports_swap_only() {
        let svc = UniswapXService::new("https://api.uniswap.org/v2/order".into());
        assert!(svc.supports(&TransactionType::Swap));
        assert!(!svc.supports(&TransactionType::Transfer));
        assert!(!svc.supports(&TransactionType::ContractCall));
    }
}
