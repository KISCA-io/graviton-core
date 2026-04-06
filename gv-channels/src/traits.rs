use std::time::Duration;

use async_trait::async_trait;

use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
use gv_types::error::GvResult;
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};
use sf_core::types::chain::ChainId;

/// Core trait that every MEV protection channel must implement.
///
/// Each channel adapter (Flashbots, MEV Blocker, Jito, etc.) provides its own
/// implementation of this trait. The router dispatches transactions to the
/// appropriate channel based on risk scoring and chain compatibility.
#[async_trait]
pub trait ProtectionChannelProvider: Send + Sync {
    /// Human-readable name of this channel (e.g. "Flashbots Protect").
    fn name(&self) -> &'static str;

    /// Returns which protection channel variant this provider implements.
    fn channel(&self) -> ProtectionChannel;

    /// The primary chain this provider targets.
    fn chain(&self) -> ChainId;

    /// Returns true if this channel can handle the given transaction type.
    fn supports(&self, tx_type: &TransactionType) -> bool;

    /// Expected submission-to-inclusion latency.
    fn expected_latency(&self) -> Duration;

    /// The rebate policy for this channel.
    fn rebate_policy(&self) -> RebatePolicy;

    /// Submits a protected transaction through this channel's endpoint.
    async fn submit(&self, tx: &ProtectedTransaction) -> GvResult<SubmissionResult>;

    /// Queries the current operational status of this channel.
    async fn status(&self) -> GvResult<ChannelStatus>;
}
