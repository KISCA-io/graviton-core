use async_trait::async_trait;
use gv_types::{GvError, GvResult, IntentProtocol, IntentResult, SwapIntent};
use sf_core::types::chain::ChainId;
use tracing::info;

use crate::traits::{IntentProtocolProvider, IntentStatus};

const ACROSS_API_BASE: &str = "https://across.to/api";

/// Across cross-chain intent protocol provider.
///
/// Across uses a network of relayers and `SpokePool` contracts to bridge
/// assets between L1 and L2 chains. The suggested-fees endpoint provides
/// fee quotes, and deposits are made on-chain via the `SpokePool`.
pub struct AcrossProvider {
    client: reqwest::Client,
}

impl AcrossProvider {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for AcrossProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl IntentProtocolProvider for AcrossProvider {
    fn name(&self) -> &'static str {
        "Across"
    }

    fn protocol(&self) -> IntentProtocol {
        IntentProtocol::Across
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
        let origin_chain_id = intent.chain.chain_id_number();

        info!(
            protocol = "Across",
            chain = %intent.chain,
            origin_chain_id,
            amount_in = %intent.amount_in,
            "creating cross-chain intent"
        );

        // Step 1: Query suggested fees from the Across API.
        // This gives us the relayer fee and recommended deposit params.
        let fee_url = format!(
            "{ACROSS_API_BASE}/suggested-fees?token={}&destinationChainId={}&amount={}&originChainId={}",
            intent.token_in,
            1, // TODO: SwapIntent needs a dest_chain field; defaulting to Ethereum L1
            intent.amount_in,
            origin_chain_id,
        );

        let fee_resp = self
            .client
            .get(&fee_url)
            .send()
            .await
            .map_err(|e| GvError::Intent(format!("Across fee query error: {e}")))?;

        if !fee_resp.status().is_success() {
            let body = fee_resp.text().await.unwrap_or_default();
            return Err(GvError::Intent(format!(
                "Across fee query failed: {body}"
            )));
        }

        let fee_data: serde_json::Value = fee_resp
            .json()
            .await
            .map_err(|e| GvError::Intent(format!("Across fee parse error: {e}")))?;

        let relay_fee_pct = fee_data["relayFeePct"]
            .as_str()
            .unwrap_or("0")
            .to_string();
        let estimated_fill_secs = fee_data["estimatedFillTimeSec"]
            .as_u64()
            .unwrap_or(120);

        info!(
            protocol = "Across",
            %relay_fee_pct,
            estimated_fill_secs,
            "fee quote received"
        );

        // Step 2: The actual deposit happens on-chain via the SpokePool contract.
        // This requires an alloy signer to call SpokePool.depositV3().
        // TODO: Implement on-chain deposit via alloy contract call:
        //   spokePool.depositV3(
        //     depositor, recipient, inputToken, outputToken,
        //     inputAmount, outputAmount, destinationChainId,
        //     exclusiveRelayer, quoteTimestamp, fillDeadline,
        //     exclusivityDeadline, message
        //   )

        // For now, we've validated the fee quote is available. The deposit_id
        // would come from the on-chain transaction receipt event log.
        let deposit_id = format!(
            "across-{}-{}-pending",
            origin_chain_id, intent.amount_in
        );

        Ok(IntentResult {
            intent_id: deposit_id,
            protocol: IntentProtocol::Across,
            estimated_fill_time_secs: estimated_fill_secs,
            estimated_price: 0.0, // TODO: compute from relay fee percentage
        })
    }

    async fn check_status(&self, intent_id: &str) -> GvResult<IntentStatus> {
        info!(protocol = "Across", intent_id, "checking deposit status");

        // Across deposit status is tracked on-chain via FilledRelay events.
        // The Across API provides a status endpoint for tracking.
        let url = format!("{ACROSS_API_BASE}/deposit/status?depositId={intent_id}");
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| GvError::Intent(format!("Across status error: {e}")))?;

        if !resp.status().is_success() {
            // Deposit may still be pending or ID format may differ.
            return Ok(IntentStatus::Pending);
        }

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GvError::Intent(format!("Across status parse error: {e}")))?;

        let status = match body["status"].as_str().unwrap_or("pending") {
            "filled" => IntentStatus::Filled,
            "expired" => IntentStatus::Expired,
            _ => IntentStatus::Pending,
        };

        Ok(status)
    }

    async fn cancel(&self, intent_id: &str) -> GvResult<()> {
        info!(protocol = "Across", intent_id, "cancellation requested");
        // Across deposits cannot be cancelled once submitted on-chain.
        // They either get filled by a relayer or expire after the fill deadline.
        Err(GvError::Intent(
            "Across deposits cannot be cancelled; they expire after the fill deadline".into(),
        ))
    }
}
