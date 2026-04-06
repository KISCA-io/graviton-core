use serde::{Deserialize, Serialize};
use sf_core::types::chain::{Address, ChainId};

/// A user's swap intent for intent-based protocols.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SwapIntent {
    pub chain: ChainId,
    pub token_in: Address,
    pub token_out: Address,
    /// Amount in smallest denomination (wei, etc.).
    pub amount_in: u128,
    /// Minimum acceptable output amount.
    pub min_amount_out: u128,
    pub recipient: Address,
    /// Unix timestamp deadline.
    pub deadline: i64,
    pub protocol: IntentProtocol,
}

/// Supported intent-based trading protocols.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum IntentProtocol {
    UniswapX,
    CowProtocol,
    Across,
    Auto,
}

impl std::fmt::Display for IntentProtocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::UniswapX => "uniswap_x",
            Self::CowProtocol => "cow_protocol",
            Self::Across => "across",
            Self::Auto => "auto",
        };
        f.write_str(s)
    }
}

/// The result of submitting a swap intent.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IntentResult {
    pub intent_id: String,
    pub protocol: IntentProtocol,
    /// Estimated fill time in seconds.
    pub estimated_fill_time_secs: u64,
    pub estimated_price: f64,
}
