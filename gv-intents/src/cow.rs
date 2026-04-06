use alloy::primitives::{B256, U256};
use alloy::signers::local::PrivateKeySigner;
use async_trait::async_trait;
use gv_types::{GvError, GvResult, IntentProtocol, IntentResult, SwapIntent};
use sf_core::types::chain::ChainId;
use tracing::info;

use crate::eip712::{self, GPv2Order, COW_BALANCE_ERC20, COW_ORDER_KIND_SELL};
use crate::traits::{IntentProtocolProvider, IntentStatus};

/// `CoW` Protocol batch-auction provider (~30s latency, MEV-protected).
pub struct CowProtocolProvider {
    client: reqwest::Client,
    signer: Option<PrivateKeySigner>,
}

impl CowProtocolProvider {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
            signer: None,
        }
    }

    #[must_use]
    pub fn with_signer(mut self, signer: PrivateKeySigner) -> Self {
        self.signer = Some(signer);
        self
    }

    /// Returns the base API URL for the given chain.
    fn api_base(chain: &ChainId) -> GvResult<&'static str> {
        match chain {
            ChainId::Ethereum => Ok("https://api.cow.fi/mainnet/api/v1"),
            ChainId::Arbitrum => Ok("https://api.cow.fi/arbitrum_one/api/v1"),
            _ => Err(GvError::Intent(format!(
                "CoW Protocol does not support chain: {chain}"
            ))),
        }
    }
}

impl Default for CowProtocolProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl IntentProtocolProvider for CowProtocolProvider {
    fn name(&self) -> &'static str {
        "CoW Protocol"
    }

    fn protocol(&self) -> IntentProtocol {
        IntentProtocol::CowProtocol
    }

    fn supported_chains(&self) -> Vec<ChainId> {
        vec![ChainId::Ethereum, ChainId::Arbitrum]
    }

    async fn create_intent(&self, intent: &SwapIntent) -> GvResult<IntentResult> {
        let base = Self::api_base(&intent.chain)?;
        let chain_id = intent.chain.chain_id_number();

        info!(
            protocol = "CoW",
            chain = %intent.chain,
            amount_in = %intent.amount_in,
            "submitting batch auction order"
        );

        let signature_hex = if let Some(signer) = &self.signer {
            let sell_token = eip712::parse_address(&intent.token_in.0)?;
            let buy_token = eip712::parse_address(&intent.token_out.0)?;
            let receiver = eip712::parse_address(&intent.recipient.0)?;

            let gpv2_order = GPv2Order {
                sellToken: sell_token,
                buyToken: buy_token,
                receiver,
                sellAmount: U256::from(intent.amount_in),
                buyAmount: U256::from(intent.min_amount_out),
                validTo: u32::try_from(intent.deadline).map_err(|_| {
                    GvError::Intent("CoW deadline overflows u32".into())
                })?,
                appData: B256::ZERO,
                feeAmount: U256::ZERO,
                kind: *COW_ORDER_KIND_SELL,
                partiallyFillable: false,
                sellTokenBalance: *COW_BALANCE_ERC20,
                buyTokenBalance: *COW_BALANCE_ERC20,
            };

            let signed = eip712::sign_cow_order(&gpv2_order, chain_id, signer).await?;
            format!("0x{}", alloy::hex::encode(&signed.signature))
        } else {
            "0x".to_string()
        };

        let from_addr = self
            .signer
            .as_ref()
            .map_or_else(|| intent.recipient.to_string(), |s| s.address().to_string());

        let order = serde_json::json!({
            "sellToken": intent.token_in.to_string(),
            "buyToken": intent.token_out.to_string(),
            "sellAmount": intent.amount_in.to_string(),
            "buyAmount": intent.min_amount_out.to_string(),
            "receiver": intent.recipient.to_string(),
            "validTo": intent.deadline,
            "appData": "0x0000000000000000000000000000000000000000000000000000000000000000",
            "feeAmount": "0",
            "kind": "sell",
            "partiallyFillable": false,
            "sellTokenBalance": "erc20",
            "buyTokenBalance": "erc20",
            "signingScheme": "eip712",
            "signature": signature_hex,
            "from": from_addr,
        });

        let url = format!("{base}/orders");
        let resp = self
            .client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&order)
            .send()
            .await
            .map_err(|e| GvError::Intent(format!("CoW API error: {e}")))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(GvError::Intent(format!(
                "CoW Protocol rejected order: {body}"
            )));
        }

        // CoW API returns the order UID as a quoted JSON string.
        let uid: String = resp
            .json()
            .await
            .map_err(|e| GvError::Intent(format!("CoW parse error: {e}")))?;

        info!(protocol = "CoW", order_uid = %uid, "order submitted");

        Ok(IntentResult {
            intent_id: uid,
            protocol: IntentProtocol::CowProtocol,
            estimated_fill_time_secs: 30, // ~1 batch auction cycle
            estimated_price: 0.0, // TODO: query /api/v1/orders/{uid} for executed price
        })
    }

    async fn check_status(&self, intent_id: &str) -> GvResult<IntentStatus> {
        info!(protocol = "CoW", intent_id, "checking order status");

        // CoW order UIDs embed the chain; try mainnet first, fall back to Arbitrum.
        let bases = [
            "https://api.cow.fi/mainnet/api/v1",
            "https://api.cow.fi/arbitrum_one/api/v1",
        ];

        for base in bases {
            let url = format!("{base}/orders/{intent_id}");
            let resp = self.client.get(&url).send().await;

            let resp = match resp {
                Ok(r) if r.status().is_success() => r,
                _ => continue,
            };

            let body: serde_json::Value = resp
                .json()
                .await
                .map_err(|e| GvError::Intent(format!("CoW status parse error: {e}")))?;

            let status = match body["status"].as_str().unwrap_or("unknown") {
                "fulfilled" => IntentStatus::Filled,
                "expired" => IntentStatus::Expired,
                "cancelled" => IntentStatus::Cancelled,
                _ => IntentStatus::Pending,
            };

            return Ok(status);
        }

        Err(GvError::Intent(format!(
            "CoW order not found: {intent_id}"
        )))
    }

    async fn cancel(&self, intent_id: &str) -> GvResult<()> {
        info!(protocol = "CoW", intent_id, "requesting order cancellation");

        // CoW Protocol supports off-chain cancellation via a signed cancellation message.
        // TODO: Implement EIP-712 cancellation signature.
        let bases = [
            "https://api.cow.fi/mainnet/api/v1",
            "https://api.cow.fi/arbitrum_one/api/v1",
        ];

        for base in bases {
            let url = format!("{base}/orders/{intent_id}");
            let resp = self
                .client
                .delete(&url)
                .header("Content-Type", "application/json")
                .json(&serde_json::json!({
                    "signature": "0x",
                    "signingScheme": "eip712",
                }))
                .send()
                .await;

            if let Ok(r) = resp {
                if r.status().is_success() {
                    return Ok(());
                }
            }
        }

        Err(GvError::Intent(format!(
            "CoW cancellation failed for: {intent_id}"
        )))
    }
}
