use serde::{Deserialize, Serialize};
use sf_core::types::chain::{Address, ChainId, TxHash};

use crate::channel::ProtectionChannel;
use crate::risk::MevRiskScore;

/// A raw user transaction before protection is applied.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UserTransaction {
    pub chain: ChainId,
    pub from: Address,
    pub to: Address,
    pub data: Vec<u8>,
    /// Value in wei (or lamports for Solana).
    pub value: u128,
    pub gas_limit: u64,
    pub nonce: Option<u64>,
}

/// A user transaction wrapped with protection metadata.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProtectedTransaction {
    pub inner: UserTransaction,
    pub channel: ProtectionChannel,
    pub risk_score: MevRiskScore,
    pub timestamp: i64,
}

/// The result of submitting a protected transaction.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SubmissionResult {
    pub tx_hash: TxHash,
    pub channel_used: ProtectionChannel,
    pub submitted_at: i64,
    pub estimated_inclusion_blocks: u32,
}
