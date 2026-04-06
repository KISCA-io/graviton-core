use std::collections::HashMap;

use gv_types::{GvError, GvResult, IntentProtocol, IntentResult, SwapIntent};
use tracing::info;

use crate::traits::IntentProtocolProvider;

/// Threshold in wei above which an order is considered "large" (~$50K).
const LARGE_ORDER_THRESHOLD: u128 = 50_000 * 10u128.pow(18);

/// Central engine that selects the best intent protocol for a given swap.
pub struct IntentEngine {
    providers: HashMap<IntentProtocol, Box<dyn IntentProtocolProvider>>,
}

impl IntentEngine {
    pub fn new() -> Self {
        Self {
            providers: HashMap::new(),
        }
    }

    pub fn register(&mut self, provider: Box<dyn IntentProtocolProvider>) {
        self.providers.insert(provider.protocol(), provider);
    }

    /// Selects the most appropriate protocol for the given intent.
    ///
    /// Selection rules (from the PRD):
    /// 1. Explicit protocol requested -> use it (if registered and chain-supported)
    /// 2. Cross-chain swaps -> Across
    /// 3. Large orders (>$50K) on CoW-supported chains -> `CoW` Protocol
    /// 4. Default -> `UniswapX` (broadest chain coverage)
    pub fn select_protocol(&self, intent: &SwapIntent) -> GvResult<IntentProtocol> {
        // Explicit protocol override — validate it's registered and supports the chain.
        if intent.protocol != IntentProtocol::Auto {
            let protocol = &intent.protocol;
            if let Some(provider) = self.providers.get(protocol) {
                if !provider.supported_chains().contains(&intent.chain) {
                    return Err(GvError::Intent(format!(
                        "{} does not support chain {}",
                        provider.name(),
                        intent.chain
                    )));
                }
                info!(
                    selected = provider.name(),
                    chain = %intent.chain,
                    reason = "explicitly requested",
                    "protocol selected"
                );
                return Ok(protocol.clone());
            }
            return Err(GvError::Intent(format!(
                "no provider registered for {protocol}"
            )));
        }

        // Auto selection: check chain support for each candidate.

        // CoW Protocol for large orders on supported chains.
        if intent.amount_in > LARGE_ORDER_THRESHOLD {
            if let Some(cow) = self.providers.get(&IntentProtocol::CowProtocol) {
                if cow.supported_chains().contains(&intent.chain) {
                    info!(
                        selected = cow.name(),
                        chain = %intent.chain,
                        amount_in = %intent.amount_in,
                        reason = "large order on CoW-supported chain (batch auction = better price)",
                        "protocol selected"
                    );
                    return Ok(IntentProtocol::CowProtocol);
                }
            }
        }

        // UniswapX as default — broadest chain support.
        if let Some(uni) = self.providers.get(&IntentProtocol::UniswapX) {
            if uni.supported_chains().contains(&intent.chain) {
                info!(
                    selected = uni.name(),
                    chain = %intent.chain,
                    amount_in = %intent.amount_in,
                    reason = "default selection — broad multi-chain coverage",
                    "protocol selected"
                );
                return Ok(IntentProtocol::UniswapX);
            }
        }

        // Fallback: pick the first registered provider that supports the chain.
        for (proto, provider) in &self.providers {
            if provider.supported_chains().contains(&intent.chain) {
                info!(
                    selected = provider.name(),
                    chain = %intent.chain,
                    reason = "fallback — only available provider for this chain",
                    "protocol selected"
                );
                return Ok(proto.clone());
            }
        }

        Err(GvError::Intent(format!(
            "no registered provider supports chain {}",
            intent.chain
        )))
    }

    /// Creates an intent by routing to the selected protocol provider.
    pub async fn create_intent(&self, intent: SwapIntent) -> GvResult<IntentResult> {
        let protocol = self.select_protocol(&intent)?;
        let provider = self
            .providers
            .get(&protocol)
            .ok_or_else(|| GvError::Intent(format!("no provider registered for {protocol}")))?;
        provider.create_intent(&intent).await
    }
}

impl Default for IntentEngine {
    fn default() -> Self {
        Self::new()
    }
}
