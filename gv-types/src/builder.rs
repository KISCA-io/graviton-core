use serde::{Deserialize, Serialize};
use sf_core::types::chain::TxHash;

/// Metadata about a block builder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BuilderInfo {
    pub name: String,
    /// Fraction of recent blocks built by this builder (0.0 - 1.0).
    pub market_share: f64,
    pub mev_policy: String,
    pub endpoint: String,
}

/// The result of submitting a bundle to a builder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BuilderResult {
    pub builder_name: String,
    pub included: bool,
    pub block_number: Option<u64>,
    pub tip_paid: u128,
}

/// A bundle of transactions to submit to a builder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bundle {
    pub transactions: Vec<TxHash>,
    /// Tip in wei to incentivize inclusion.
    pub tip: u128,
    pub target_block: u64,
}
