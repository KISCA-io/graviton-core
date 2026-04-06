use gv_types::error::{GvError, GvResult};
use sf_core::types::chain::ChainId;

use crate::traits::ProtectionChannelProvider;

/// Registry that holds all configured channel providers and provides
/// chain-aware and name-based lookups.
pub struct ChannelRegistry {
    providers: Vec<Box<dyn ProtectionChannelProvider>>,
}

impl ChannelRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    /// Registers a channel provider.
    pub fn register(&mut self, provider: Box<dyn ProtectionChannelProvider>) {
        self.providers.push(provider);
    }

    /// Builder-style registration.
    #[must_use]
    pub fn with(mut self, provider: Box<dyn ProtectionChannelProvider>) -> Self {
        self.register(provider);
        self
    }

    /// Returns all providers that target the given chain.
    pub fn channels_for_chain(&self, chain: &ChainId) -> Vec<&dyn ProtectionChannelProvider> {
        self.providers
            .iter()
            .filter(|p| p.chain() == *chain)
            .map(AsRef::as_ref)
            .collect()
    }

    /// Looks up a provider by its human-readable name.
    pub fn get_by_name(&self, name: &str) -> GvResult<&dyn ProtectionChannelProvider> {
        self.providers
            .iter()
            .find(|p| p.name() == name)
            .map(AsRef::as_ref)
            .ok_or_else(|| {
                GvError::Channel(format!("No provider registered with name \"{name}\""))
            })
    }

    /// Returns the number of registered providers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.providers.len()
    }

    /// Returns true if no providers are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    /// Returns all registered providers as a slice.
    pub fn all(&self) -> &[Box<dyn ProtectionChannelProvider>] {
        &self.providers
    }
}

impl Default for ChannelRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
    use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
    use std::time::Duration;

    struct MockProvider {
        provider_name: &'static str,
        chan: ProtectionChannel,
        target_chain: ChainId,
    }

    impl MockProvider {
        fn new(name: &'static str, chan: ProtectionChannel, chain: ChainId) -> Self {
            Self {
                provider_name: name,
                chan,
                target_chain: chain,
            }
        }
    }

    #[async_trait]
    impl ProtectionChannelProvider for MockProvider {
        fn name(&self) -> &'static str {
            self.provider_name
        }

        fn channel(&self) -> ProtectionChannel {
            self.chan.clone()
        }

        fn chain(&self) -> ChainId {
            self.target_chain.clone()
        }

        fn supports(&self, _tx_type: &TransactionType) -> bool {
            true
        }

        fn expected_latency(&self) -> Duration {
            Duration::from_millis(100)
        }

        fn rebate_policy(&self) -> RebatePolicy {
            RebatePolicy::None
        }

        async fn submit(&self, _tx: &ProtectedTransaction) -> GvResult<SubmissionResult> {
            Ok(SubmissionResult {
                tx_hash: sf_core::types::chain::TxHash("0x0".into()),
                channel_used: self.chan.clone(),
                submitted_at: 0,
                estimated_inclusion_blocks: 1,
            })
        }

        async fn status(&self) -> GvResult<ChannelStatus> {
            Ok(ChannelStatus::Active)
        }
    }

    #[test]
    fn empty_registry() {
        let reg = ChannelRegistry::new();
        assert!(reg.is_empty());
        assert_eq!(reg.len(), 0);
    }

    #[test]
    fn register_and_get_by_name() {
        let reg = ChannelRegistry::new().with(Box::new(MockProvider::new(
            "Flashbots Protect",
            ProtectionChannel::Flashbots,
            ChainId::Ethereum,
        )));

        assert_eq!(reg.len(), 1);
        let svc = reg.get_by_name("Flashbots Protect").unwrap();
        assert_eq!(svc.channel(), ProtectionChannel::Flashbots);
    }

    #[test]
    fn get_by_name_missing_returns_error() {
        let reg = ChannelRegistry::new();
        assert!(reg.get_by_name("Flashbots Protect").is_err());
    }

    #[test]
    fn channels_for_chain_filters_correctly() {
        let reg = ChannelRegistry::new()
            .with(Box::new(MockProvider::new(
                "Flashbots",
                ProtectionChannel::Flashbots,
                ChainId::Ethereum,
            )))
            .with(Box::new(MockProvider::new(
                "Jito",
                ProtectionChannel::Jito,
                ChainId::Solana,
            )))
            .with(Box::new(MockProvider::new(
                "MEV Blocker",
                ProtectionChannel::MevBlocker,
                ChainId::Ethereum,
            )));

        let eth_channels = reg.channels_for_chain(&ChainId::Ethereum);
        assert_eq!(eth_channels.len(), 2);

        let sol_channels = reg.channels_for_chain(&ChainId::Solana);
        assert_eq!(sol_channels.len(), 1);
        assert_eq!(sol_channels[0].name(), "Jito");

        let bsc_channels = reg.channels_for_chain(&ChainId::Bsc);
        assert!(bsc_channels.is_empty());
    }

    #[test]
    fn builder_pattern() {
        let reg = ChannelRegistry::new()
            .with(Box::new(MockProvider::new(
                "Flashbots",
                ProtectionChannel::Flashbots,
                ChainId::Ethereum,
            )))
            .with(Box::new(MockProvider::new(
                "Jito",
                ProtectionChannel::Jito,
                ChainId::Solana,
            )));

        assert_eq!(reg.len(), 2);
    }

    #[test]
    fn all_returns_slice() {
        let reg = ChannelRegistry::new()
            .with(Box::new(MockProvider::new(
                "Flashbots",
                ProtectionChannel::Flashbots,
                ChainId::Ethereum,
            )));

        assert_eq!(reg.all().len(), 1);
    }
}
