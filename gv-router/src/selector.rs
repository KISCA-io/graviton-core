use gv_channels::ProtectionChannelProvider;
use gv_types::channel::{ProtectionChannel, TransactionType};
use gv_types::risk::RiskLevel;
use sf_core::types::chain::ChainId;

/// Per-chain channel selection logic from PRD Section V.2.1.
///
/// Priority ordering:
/// - Ethereum high-risk swap: `UniswapX` > `CoW` > MEV Blocker > MEV-Share > Flashbots
/// - Ethereum low-risk: MEV Blocker > Flashbots
/// - Solana: Jito
/// - Arbitrum: Timeboost
/// - Polygon: `FastLane`
/// - Other L2s (Base, BSC, Avalanche): Sequencer
/// - Non-swap / fallback: Flashbots > Direct
pub struct ChannelSelector;

impl ChannelSelector {
    /// Returns the priority-ordered list of preferred channels for the given
    /// chain, transaction type, and risk level.
    #[must_use]
    pub fn priority_order(
        chain: &ChainId,
        tx_type: &TransactionType,
        risk_level: &RiskLevel,
    ) -> Vec<ProtectionChannel> {
        match chain {
            ChainId::Ethereum => Self::ethereum_priority(tx_type, risk_level),
            ChainId::Solana => vec![ProtectionChannel::Jito],
            ChainId::Arbitrum => vec![ProtectionChannel::Timeboost],
            ChainId::Polygon => vec![ProtectionChannel::FastLane, ProtectionChannel::Sequencer],
            ChainId::Base | ChainId::Bsc | ChainId::Avalanche | ChainId::Custom(_) => {
                vec![ProtectionChannel::Sequencer]
            }
        }
    }

    fn ethereum_priority(tx_type: &TransactionType, risk_level: &RiskLevel) -> Vec<ProtectionChannel> {
        match tx_type {
            TransactionType::Swap => {
                if matches!(risk_level, RiskLevel::High | RiskLevel::Critical) {
                    vec![
                        ProtectionChannel::UniswapX,
                        ProtectionChannel::CowProtocol,
                        ProtectionChannel::MevBlocker,
                        ProtectionChannel::MevShare,
                        ProtectionChannel::Flashbots,
                    ]
                } else {
                    vec![
                        ProtectionChannel::MevBlocker,
                        ProtectionChannel::Flashbots,
                    ]
                }
            }
            _ => vec![
                ProtectionChannel::Flashbots,
                ProtectionChannel::DirectBuilder,
            ],
        }
    }

    /// From the available providers, select the best one according to
    /// the priority ordering for the given context.
    pub fn select<'a>(
        providers: &[&'a dyn ProtectionChannelProvider],
        chain: &ChainId,
        tx_type: &TransactionType,
        risk_level: &RiskLevel,
    ) -> Option<&'a dyn ProtectionChannelProvider> {
        let priority = Self::priority_order(chain, tx_type, risk_level);

        for preferred in &priority {
            for provider in providers {
                if provider.channel() == *preferred && provider.supports(tx_type) {
                    return Some(*provider);
                }
            }
        }

        // If no priority match, take the first compatible provider.
        providers.iter().find(|p| p.supports(tx_type)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eth_high_risk_swap_prefers_uniswapx() {
        let order =
            ChannelSelector::priority_order(&ChainId::Ethereum, &TransactionType::Swap, &RiskLevel::High);
        assert_eq!(order[0], ProtectionChannel::UniswapX);
        assert_eq!(order.len(), 5);
    }

    #[test]
    fn eth_low_risk_swap_prefers_mev_blocker() {
        let order =
            ChannelSelector::priority_order(&ChainId::Ethereum, &TransactionType::Swap, &RiskLevel::Low);
        assert_eq!(order[0], ProtectionChannel::MevBlocker);
        assert_eq!(order.len(), 2);
    }

    #[test]
    fn eth_non_swap_prefers_flashbots() {
        let order = ChannelSelector::priority_order(
            &ChainId::Ethereum,
            &TransactionType::Transfer,
            &RiskLevel::Low,
        );
        assert_eq!(order[0], ProtectionChannel::Flashbots);
    }

    #[test]
    fn solana_uses_jito() {
        let order =
            ChannelSelector::priority_order(&ChainId::Solana, &TransactionType::Swap, &RiskLevel::High);
        assert_eq!(order, vec![ProtectionChannel::Jito]);
    }

    #[test]
    fn arbitrum_uses_timeboost() {
        let order = ChannelSelector::priority_order(
            &ChainId::Arbitrum,
            &TransactionType::Swap,
            &RiskLevel::Medium,
        );
        assert_eq!(order, vec![ProtectionChannel::Timeboost]);
    }

    #[test]
    fn polygon_uses_fastlane() {
        let order =
            ChannelSelector::priority_order(&ChainId::Polygon, &TransactionType::Swap, &RiskLevel::Low);
        assert_eq!(order[0], ProtectionChannel::FastLane);
    }

    #[test]
    fn base_uses_sequencer() {
        let order =
            ChannelSelector::priority_order(&ChainId::Base, &TransactionType::Swap, &RiskLevel::Low);
        assert_eq!(order, vec![ProtectionChannel::Sequencer]);
    }
}
