use async_trait::async_trait;
use gv_types::{GvResult, IntentProtocol, IntentResult, SwapIntent};
use serde::{Deserialize, Serialize};
use sf_core::types::chain::ChainId;

/// Status of an intent as it moves through its lifecycle.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum IntentStatus {
    Pending,
    Filling,
    Filled,
    Expired,
    Cancelled,
}

/// Trait that each intent protocol provider must implement.
#[async_trait]
pub trait IntentProtocolProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn protocol(&self) -> IntentProtocol;
    fn supported_chains(&self) -> Vec<ChainId>;
    async fn create_intent(&self, intent: &SwapIntent) -> GvResult<IntentResult>;
    async fn check_status(&self, intent_id: &str) -> GvResult<IntentStatus>;
    async fn cancel(&self, intent_id: &str) -> GvResult<()>;
}
