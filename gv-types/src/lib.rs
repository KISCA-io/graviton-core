pub mod builder;
pub mod channel;
pub mod error;
pub mod intent;
pub mod result;
pub mod risk;
pub mod transaction;

// Re-export the most commonly used types at the crate level for convenience.
pub use channel::{ChannelInfo, ChannelStatus, ProtectionChannel, RebatePolicy, TransactionType};
pub use error::{GvError, GvResult};
pub use intent::{IntentProtocol, IntentResult, SwapIntent};
pub use result::{RoutingEvent, RoutingResult};
pub use risk::{MevRiskScore, RiskFactor, RiskLevel};
pub use transaction::{ProtectedTransaction, SubmissionResult, UserTransaction};
