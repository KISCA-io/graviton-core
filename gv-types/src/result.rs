use serde::{Deserialize, Serialize};
use sf_core::types::chain::TxHash;

use crate::channel::ProtectionChannel;
use crate::risk::MevRiskScore;

/// The outcome of routing a transaction through a protection channel.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RoutingResult {
    pub tx_hash: TxHash,
    pub channel_used: ProtectionChannel,
    pub risk_score: MevRiskScore,
    pub estimated_savings_usd: f64,
    pub route_reason: String,
}

/// Lifecycle events for a routed transaction.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum RoutingEvent {
    Submitted { tx_hash: TxHash, channel: ProtectionChannel },
    Included { tx_hash: TxHash, block_number: u64 },
    Failed { tx_hash: TxHash, reason: String },
    RebateReceived { tx_hash: TxHash, amount_usd: f64 },
}
