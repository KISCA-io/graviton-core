use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use gv_types::channel::ProtectionChannel;
use sf_core::types::chain::ChainId;

/// Top-level configuration for a Graviton instance.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GravitonConfig {
    /// RPC endpoints per chain for simulation and submission.
    pub rpc_urls: HashMap<ChainId, String>,
    /// Per-chain ordered preference for protection channels.
    pub preferred_channels: HashMap<ChainId, Vec<ProtectionChannel>>,
    /// Maximum acceptable channel latency in milliseconds.
    pub max_latency_ms: u64,
    /// Whether to route eligible swaps through intent protocols.
    pub enable_intents: bool,
    /// Whether to fan out bundles to block builders.
    pub enable_builders: bool,
}

impl Default for GravitonConfig {
    fn default() -> Self {
        Self {
            rpc_urls: HashMap::new(),
            preferred_channels: HashMap::new(),
            max_latency_ms: 2000,
            enable_intents: true,
            enable_builders: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_values() {
        let cfg = GravitonConfig::default();
        assert!(cfg.rpc_urls.is_empty());
        assert!(cfg.preferred_channels.is_empty());
        assert_eq!(cfg.max_latency_ms, 2000);
        assert!(cfg.enable_intents);
        assert!(!cfg.enable_builders);
    }

    #[test]
    fn config_serde_roundtrip() {
        let mut cfg = GravitonConfig::default();
        cfg.rpc_urls
            .insert(ChainId::Ethereum, "https://eth.rpc".into());
        cfg.preferred_channels.insert(
            ChainId::Ethereum,
            vec![ProtectionChannel::Flashbots, ProtectionChannel::MevBlocker],
        );
        let json = serde_json::to_string(&cfg).unwrap();
        let decoded: GravitonConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.max_latency_ms, cfg.max_latency_ms);
        assert_eq!(decoded.rpc_urls.len(), 1);
        assert_eq!(decoded.preferred_channels[&ChainId::Ethereum].len(), 2);
    }
}
