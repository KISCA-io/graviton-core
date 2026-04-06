use serde::{Deserialize, Serialize};
use sf_core::types::chain::ChainId;

/// A supported MEV protection channel.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ProtectionChannel {
    Flashbots,
    MevBlocker,
    MevShare,
    Jito,
    CowProtocol,
    UniswapX,
    DirectBuilder,
    Timeboost,
    FastLane,
    Sequencer,
}

impl std::fmt::Display for ProtectionChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Flashbots => "flashbots",
            Self::MevBlocker => "mev_blocker",
            Self::MevShare => "mev_share",
            Self::Jito => "jito",
            Self::CowProtocol => "cow_protocol",
            Self::UniswapX => "uniswap_x",
            Self::DirectBuilder => "direct_builder",
            Self::Timeboost => "timeboost",
            Self::FastLane => "fast_lane",
            Self::Sequencer => "sequencer",
        };
        f.write_str(s)
    }
}

/// Metadata describing a protection channel's current state.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ChannelInfo {
    pub name: String,
    pub chain: ChainId,
    pub status: ChannelStatus,
    /// Average observed latency in milliseconds.
    pub latency_ms: u64,
    pub rebate_policy: RebatePolicy,
}

/// Operational status of a channel.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ChannelStatus {
    Active,
    Degraded,
    Offline,
}

/// How a channel handles MEV rebates to users.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum RebatePolicy {
    None,
    Fixed(f64),
    Variable { min: f64, max: f64 },
}

/// High-level classification of a user's transaction.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum TransactionType {
    Swap,
    Transfer,
    ContractCall,
    Other,
}

impl std::fmt::Display for TransactionType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Swap => "swap",
            Self::Transfer => "transfer",
            Self::ContractCall => "contract_call",
            Self::Other => "other",
        };
        f.write_str(s)
    }
}
