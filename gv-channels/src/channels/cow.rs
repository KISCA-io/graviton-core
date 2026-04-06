use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

use crate::traits::ProtectionChannelProvider;

/// `CoW` Protocol (Coincidence of Wants) channel.
///
/// Batches user orders and matches them off-chain via solvers that compete on
/// price. Provides MEV protection through batch auctions and coincidence-of-wants
/// matching, plus surplus sharing.
pub struct CowProtocolService {
    client: Client,
    endpoint: String,
}

impl CowProtocolService {
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
        }
    }
}

#[async_trait]
impl ProtectionChannelProvider for CowProtocolService {
    fn name(&self) -> &'static str {
        "CoW Protocol"
    }

    fn channel(&self) -> ProtectionChannel {
        ProtectionChannel::CowProtocol
    }

    fn chain(&self) -> ChainId {
        ChainId::Ethereum
    }

    fn supports(&self, tx_type: &TransactionType) -> bool {
        matches!(tx_type, TransactionType::Swap)
    }

    fn expected_latency(&self) -> Duration {
        Duration::from_secs(30)
    }

    fn rebate_policy(&self) -> RebatePolicy {
        RebatePolicy::Variable {
            min: 0.0,
            max: 1.0,
        }
    }

    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
        info!(channel = "cow_protocol", "Submitting protected transaction");

        // TODO: In production, construct the full CoW order struct with proper
        // EIP-712 signature. These placeholder tokens/amounts would come from
        // order parameters, not the raw tx fields.
        let body = serde_json::json!({
            "from": tx.inner.from.0,
            "sellToken": "0x0000000000000000000000000000000000000000",
            "buyToken": "0x0000000000000000000000000000000000000000",
            "sellAmount": tx.inner.value.to_string(),
            "buyAmount": "0",
            "validTo": chrono::Utc::now().timestamp() + 1200,
            "appData": "0x0000000000000000000000000000000000000000000000000000000000000000",
            "feeAmount": "0",
            "kind": "sell",
            "signature": format!("0x{}", hex_encode(&tx.inner.data)),
            "signingScheme": "eip712",
        });

        let resp = self
            .client
            .post(format!("{}/api/v1/orders", self.endpoint))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| GvError::Http(format!("CoW Protocol request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(channel = "cow_protocol", %status, body = %text, "Request rejected");
            return Err(GvError::Channel(format!(
                "CoW Protocol returned status {status}: {text}"
            )));
        }

        let order_uid: String = resp
            .json()
            .await
            .map_err(|e| GvError::Serialization(format!("Failed to parse CoW response: {e}")))?;

        info!(channel = "cow_protocol", %order_uid, "Order submitted");

        Ok(SubmissionResult {
            tx_hash: sf_core::types::chain::TxHash(order_uid),
            channel_used: ProtectionChannel::CowProtocol,
            submitted_at: chrono::Utc::now().timestamp(),
            estimated_inclusion_blocks: 5,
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
        let svc = CowProtocolService::new("https://api.cow.fi".into());
        assert_eq!(svc.name(), "CoW Protocol");
        assert_eq!(svc.channel(), ProtectionChannel::CowProtocol);
    }

    #[test]
    fn supports_swap_only() {
        let svc = CowProtocolService::new("https://api.cow.fi".into());
        assert!(svc.supports(&TransactionType::Swap));
        assert!(!svc.supports(&TransactionType::Transfer));
    }

    #[test]
    fn high_latency() {
        let svc = CowProtocolService::new("https://api.cow.fi".into());
        assert_eq!(svc.expected_latency(), Duration::from_secs(30));
    }
}
