use tracing::info;

use gv_channels::ChannelRegistry;
use gv_intents::IntentEngine;
use gv_simulation::{MevRiskAnalyzer, SimulationResult, TransactionSimulator};
use gv_types::channel::{ChannelInfo, ChannelStatus, ProtectionChannel, TransactionType};
use gv_types::error::{GvError, GvResult};
use gv_types::result::RoutingResult;
use gv_types::risk::{MevRiskScore, RiskLevel};
use gv_types::transaction::{ProtectedTransaction, UserTransaction};
use sf_core::types::chain::ChainId;

use crate::config::GravitonConfig;
use crate::fallback::FallbackPolicy;
use crate::scorer::ChannelScorer;
use crate::selector::ChannelSelector;

/// The main Graviton MEV protection engine (PRD Section V.2.3).
///
/// Orchestrates all subsystems: channel registry, risk analysis, simulation,
/// intent engine, channel scoring, and selection.
pub struct Graviton {
    config: GravitonConfig,
    registry: ChannelRegistry,
    intent_engine: IntentEngine,
    simulator: TransactionSimulator,
    risk_analyzer: MevRiskAnalyzer,
    scorer: ChannelScorer,
}

impl Graviton {
    /// Creates a new Graviton instance with the given config and channel registry.
    #[must_use]
    pub fn new(config: GravitonConfig, registry: ChannelRegistry) -> Self {
        let rpc_url = config
            .rpc_urls
            .get(&ChainId::Ethereum)
            .cloned()
            .unwrap_or_else(|| "http://localhost:8545".into());

        let scorer = ChannelScorer::new(config.max_latency_ms);
        let simulator = TransactionSimulator::new(rpc_url);

        info!(
            intents = config.enable_intents,
            builders = config.enable_builders,
            max_latency_ms = config.max_latency_ms,
            "Graviton engine initialized"
        );

        Self {
            config,
            registry,
            intent_engine: IntentEngine::new(),
            simulator,
            risk_analyzer: MevRiskAnalyzer,
            scorer,
        }
    }

    /// Creates a Graviton instance with default config and an empty registry.
    #[must_use]
    pub fn with_defaults() -> Self {
        Self::new(GravitonConfig::default(), ChannelRegistry::new())
    }

    /// Protect a transaction through the optimal MEV-safe channel.
    ///
    /// 1. Simulate the transaction and analyze MEV risk.
    /// 2. If high-risk swap and intents enabled, try `IntentEngine`.
    /// 3. Otherwise, use `ChannelSelector` to pick the best channel.
    /// 4. Submit with `FallbackPolicy` (try next on failure, never public mempool).
    pub async fn protect(&mut self, tx: UserTransaction) -> GvResult<RoutingResult> {
        let risk_score = self.analyze_internal(&tx).await?;
        let tx_type = classify_tx(&tx);

        // High-risk swaps can be routed through intent protocols.
        if self.config.enable_intents
            && tx_type == TransactionType::Swap
            && matches!(risk_score.level, RiskLevel::High | RiskLevel::Critical)
        {
            info!(
                risk = risk_score.score,
                "High-risk swap detected, attempting intent-based routing"
            );
            // Intent routing would go here; for now we fall through to
            // channel-based routing since SwapIntent requires token addresses
            // not present in UserTransaction.
        }

        let chain_providers = self.registry.channels_for_chain(&tx.chain);
        if chain_providers.is_empty() {
            return Err(GvError::Routing(format!(
                "No protection channels available for chain {}",
                tx.chain
            )));
        }

        // Use selector to find the best channel.
        let selected = ChannelSelector::select(
            &chain_providers,
            &tx.chain,
            &tx_type,
            &risk_score.level,
        )
        .ok_or_else(|| {
            GvError::Routing(format!(
                "No channels support transaction type {tx_type} on chain {}",
                tx.chain
            ))
        })?;

        let selected_channel = selected.channel();
        let selected_name = selected.name();

        info!(
            channel = selected_name,
            chain = %tx.chain,
            risk_score = risk_score.score,
            "Selected protection channel"
        );

        let protected = ProtectedTransaction {
            inner: tx,
            channel: selected_channel,
            risk_score: risk_score.clone(),
            timestamp: chrono::Utc::now().timestamp(),
        };

        // Submit with fallback policy.
        let submission = FallbackPolicy::submit_with_fallback(
            &chain_providers,
            &protected,
            &tx_type,
        )
        .await?;

        Ok(RoutingResult {
            tx_hash: submission.tx_hash,
            channel_used: submission.channel_used,
            risk_score,
            estimated_savings_usd: 0.0,
            route_reason: format!("Selected {selected_name} via priority ordering"),
        })
    }

    /// Protect a transaction through a specific channel.
    pub async fn protect_via(
        &self,
        tx: UserTransaction,
        channel: ProtectionChannel,
    ) -> GvResult<RoutingResult> {
        let risk_score = self.analyze(&tx).await?;

        let provider = self
            .registry
            .all()
            .iter()
            .find(|p| p.channel() == channel && p.chain() == tx.chain)
            .ok_or_else(|| {
                GvError::Routing(format!(
                    "Channel {channel} not available on chain {}",
                    tx.chain
                ))
            })?;

        let protected = ProtectedTransaction {
            inner: tx,
            channel: channel.clone(),
            risk_score: risk_score.clone(),
            timestamp: chrono::Utc::now().timestamp(),
        };

        let submission = provider.submit(&protected).await?;

        Ok(RoutingResult {
            tx_hash: submission.tx_hash,
            channel_used: submission.channel_used,
            risk_score,
            estimated_savings_usd: 0.0,
            route_reason: format!("User-selected channel: {channel}"),
        })
    }

    /// Analyze a transaction for MEV risk without submitting.
    #[allow(clippy::unused_async)]
    pub async fn analyze(&self, tx: &UserTransaction) -> GvResult<MevRiskScore> {
        let sim = SimulationResult {
            success: true,
            gas_used: tx.gas_limit,
            output: vec![],
            state_changes: vec![],
            logs: vec![],
        };
        Ok(self.risk_analyzer.analyze(tx, &sim))
    }

    /// Internal analysis that uses the simulator (requires `&mut self`).
    async fn analyze_internal(&mut self, tx: &UserTransaction) -> GvResult<MevRiskScore> {
        let sim = self.simulator.simulate(tx).await?;
        Ok(self.risk_analyzer.analyze(tx, &sim))
    }

    /// List available protection channels for a given chain.
    #[allow(clippy::cast_possible_truncation)]
    pub fn channels_for(&self, chain: &ChainId) -> Vec<ChannelInfo> {
        self.registry
            .channels_for_chain(chain)
            .iter()
            .map(|p| ChannelInfo {
                name: p.name().to_string(),
                chain: p.chain(),
                status: ChannelStatus::Active,
                latency_ms: p.expected_latency().as_millis() as u64,
                rebate_policy: p.rebate_policy(),
            })
            .collect()
    }

    /// Returns the current configuration.
    #[must_use]
    pub fn config(&self) -> &GravitonConfig {
        &self.config
    }

    /// Returns a reference to the channel registry.
    #[must_use]
    pub fn registry(&self) -> &ChannelRegistry {
        &self.registry
    }

    /// Returns a reference to the scorer.
    #[must_use]
    pub fn scorer(&self) -> &ChannelScorer {
        &self.scorer
    }

    /// Returns a reference to the intent engine.
    #[must_use]
    pub fn intent_engine(&self) -> &IntentEngine {
        &self.intent_engine
    }
}

/// Classify a user transaction into a high-level type based on calldata.
fn classify_tx(tx: &UserTransaction) -> TransactionType {
    if tx.data.is_empty() {
        return TransactionType::Transfer;
    }
    if tx.data.len() >= 4 {
        let selector = &tx.data[..4];
        if selector == [0x38, 0xed, 0x17, 0x39]    // swapExactTokensForTokens
            || selector == [0x5c, 0x11, 0xd7, 0x95] // swapExactETHForTokens
            || selector == [0xc0, 0x4b, 0x8d, 0x59] // exactInputSingle (UniV3)
            || selector == [0x04, 0xe4, 0x5a, 0xaf] // exactInputSingle (V3 alt)
            || selector == [0xb8, 0x58, 0x18, 0x3f] // exactInput (V3)
        {
            return TransactionType::Swap;
        }
    }
    TransactionType::ContractCall
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_core::types::chain::Address;

    #[test]
    fn classify_empty_data_as_transfer() {
        let tx = UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xdead".into()),
            to: Address("0xbeef".into()),
            data: vec![],
            value: 1_000_000,
            gas_limit: 21_000,
            nonce: Some(0),
        };
        assert_eq!(classify_tx(&tx), TransactionType::Transfer);
    }

    #[test]
    fn classify_swap_selector() {
        let tx = UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xdead".into()),
            to: Address("0xbeef".into()),
            data: vec![0x38, 0xed, 0x17, 0x39, 0x00],
            value: 0,
            gas_limit: 200_000,
            nonce: Some(1),
        };
        assert_eq!(classify_tx(&tx), TransactionType::Swap);
    }

    #[test]
    fn classify_unknown_calldata_as_contract_call() {
        let tx = UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xdead".into()),
            to: Address("0xbeef".into()),
            data: vec![0xff, 0xee, 0xdd, 0xcc],
            value: 0,
            gas_limit: 200_000,
            nonce: Some(1),
        };
        assert_eq!(classify_tx(&tx), TransactionType::ContractCall);
    }

    #[test]
    fn with_defaults_creates_instance() {
        let gv = Graviton::with_defaults();
        assert!(gv.config().enable_intents);
        assert!(gv.channels_for(&ChainId::Ethereum).is_empty());
    }

    #[test]
    fn custom_config() {
        let config = GravitonConfig {
            enable_intents: false,
            enable_builders: true,
            max_latency_ms: 500,
            ..GravitonConfig::default()
        };
        let gv = Graviton::new(config, ChannelRegistry::new());
        assert!(!gv.config().enable_intents);
        assert!(gv.config().enable_builders);
        assert_eq!(gv.config().max_latency_ms, 500);
    }

    #[tokio::test]
    async fn protect_fails_with_no_channels() {
        let mut gv = Graviton::with_defaults();
        let tx = UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xdead".into()),
            to: Address("0xbeef".into()),
            data: vec![],
            value: 0,
            gas_limit: 21_000,
            nonce: Some(0),
        };
        let result = gv.protect(tx).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn analyze_returns_risk_score() {
        let gv = Graviton::with_defaults();
        let tx = UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xdead".into()),
            to: Address("0xbeef".into()),
            data: vec![],
            value: 1000,
            gas_limit: 21_000,
            nonce: None,
        };
        let score = gv.analyze(&tx).await.unwrap();
        assert!(score.score <= 100);
    }
}
