use alloy::primitives::U256;
use alloy::signers::local::PrivateKeySigner;
use async_trait::async_trait;
use gv_types::{GvError, GvResult, IntentProtocol, IntentResult, SwapIntent};
use sf_core::types::chain::ChainId;
use tracing::info;

use crate::eip712::{self, ExclusiveDutchOrder};
use crate::traits::{IntentProtocolProvider, IntentStatus};

const UNISWAPX_ORDER_ENDPOINT: &str = "https://api.uniswap.org/v2/order";
const UNISWAPX_STATUS_ENDPOINT: &str = "https://api.uniswap.org/v2/order";

/// `UniswapX` Exclusive Dutch Order provider.
pub struct UniswapXProvider {
    client: reqwest::Client,
    signer: Option<PrivateKeySigner>,
}

impl UniswapXProvider {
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
}

impl Default for UniswapXProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl IntentProtocolProvider for UniswapXProvider {
    fn name(&self) -> &'static str {
        "UniswapX"
    }

    fn protocol(&self) -> IntentProtocol {
        IntentProtocol::UniswapX
    }

    fn supported_chains(&self) -> Vec<ChainId> {
        vec![
            ChainId::Ethereum,
            ChainId::Arbitrum,
            ChainId::Base,
            ChainId::Custom(10), // Optimism
            ChainId::Polygon,
        ]
    }

    async fn create_intent(&self, intent: &SwapIntent) -> GvResult<IntentResult> {
        let chain_id = intent.chain.chain_id_number();
        info!(
            protocol = "UniswapX",
            chain = %intent.chain,
            chain_id,
            amount_in = %intent.amount_in,
            "creating exclusive dutch order"
        );

        let (encoded_order, signature) = if let Some(signer) = &self.signer {
            let input_token = eip712::parse_address(&intent.token_in.0)?;
            let output_token = eip712::parse_address(&intent.token_out.0)?;

            let order = ExclusiveDutchOrder {
                reactor: match chain_id {
                    42161 => eip712::UNISWAPX_REACTOR_ARB,
                    _ => eip712::UNISWAPX_REACTOR_ETH,
                },
                swapper: signer.address(),
                nonce: U256::from(1),
                deadline: U256::from(u64::try_from(intent.deadline).unwrap_or(0)),
                inputToken: input_token,
                inputAmount: U256::from(intent.amount_in),
                outputToken: output_token,
                outputMinAmount: U256::from(intent.min_amount_out),
            };

            let signed = eip712::sign_uniswapx_order(&order, chain_id, signer).await?;
            let encoded = alloy::sol_types::SolStruct::eip712_encode_data(&order);
            (
                format!("0x{}", alloy::hex::encode(&encoded)),
                format!("0x{}", alloy::hex::encode(&signed.signature)),
            )
        } else {
            ("0x".to_string(), "0x".to_string())
        };

        let order = serde_json::json!({
            "encodedOrder": encoded_order,
            "signature": signature,
            "chainId": chain_id,
            "orderType": "Dutch_V2",
            "input": {
                "token": intent.token_in.to_string(),
                "amount": intent.amount_in.to_string(),
            },
            "outputs": [{
                "token": intent.token_out.to_string(),
                "amount": intent.min_amount_out.to_string(),
            }],
            "deadline": intent.deadline,
        });

        let resp = self
            .client
            .post(UNISWAPX_ORDER_ENDPOINT)
            .header("Content-Type", "application/json")
            .json(&order)
            .send()
            .await
            .map_err(|e| GvError::Intent(format!("UniswapX API error: {e}")))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(GvError::Intent(format!(
                "UniswapX rejected order: {body}"
            )));
        }

        let result: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Intent(format!("UniswapX parse error: {e}")))?;

        let intent_id = result["orderHash"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();

        info!(protocol = "UniswapX", %intent_id, "order submitted");

        Ok(IntentResult {
            intent_id,
            protocol: IntentProtocol::UniswapX,
            estimated_fill_time_secs: 12, // ~1 Ethereum block
            estimated_price: 0.0, // TODO: parse from Dutch auction decay params
        })
    }

    async fn check_status(&self, intent_id: &str) -> GvResult<IntentStatus> {
        info!(protocol = "UniswapX", intent_id, "checking order status");

        let url = format!("{UNISWAPX_STATUS_ENDPOINT}/{intent_id}");
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| GvError::Intent(format!("UniswapX status error: {e}")))?;

        if !resp.status().is_success() {
            return Err(GvError::Intent(format!(
                "UniswapX status check failed: {}",
                resp.status()
            )));
        }

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Intent(format!("UniswapX status parse error: {e}")))?;

        let status = match body["orderStatus"].as_str().unwrap_or("unknown") {
            "filled" => IntentStatus::Filled,
            "expired" | "insufficientFunds" => IntentStatus::Expired,
            "cancelled" => IntentStatus::Cancelled,
            _ => IntentStatus::Pending,
        };

        Ok(status)
    }

    async fn cancel(&self, intent_id: &str) -> GvResult<()> {
        info!(protocol = "UniswapX", intent_id, "cancelling order");
        // UniswapX cancellation requires an on-chain transaction calling
        // the ExclusiveDutchOrderReactor.cancel() function. This needs
        // a signer with gas, so we log the intent but cannot execute
        // without wallet integration.
        // TODO: Implement on-chain cancellation via alloy signer
        Err(GvError::Intent(
            "UniswapX cancellation requires on-chain transaction (not yet implemented)".into(),
        ))
    }
}
