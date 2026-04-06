use tracing::{info, warn};

use gv_channels::ProtectionChannelProvider;
use gv_types::channel::TransactionType;
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::{ProtectedTransaction, SubmissionResult};

/// Fallback policy: on primary channel failure, try the next channels in the
/// scored list. Never falls back to an unprotected public mempool.
pub struct FallbackPolicy;

impl FallbackPolicy {
    /// Attempt to submit through each provider in order until one succeeds.
    /// Returns the first successful result, or an error if all providers fail.
    pub async fn submit_with_fallback(
        providers: &[&dyn ProtectionChannelProvider],
        protected_tx: &ProtectedTransaction,
        tx_type: &TransactionType,
    ) -> GvResult<SubmissionResult> {
        let compatible: Vec<_> = providers
            .iter()
            .filter(|p| p.supports(tx_type))
            .collect();

        if compatible.is_empty() {
            return Err(GvError::Routing(
                "No compatible channels available for fallback".into(),
            ));
        }

        let mut last_error = None;

        for (i, provider) in compatible.iter().enumerate() {
            match provider.submit(protected_tx).await {
                Ok(result) => {
                    if i > 0 {
                        info!(
                            channel = provider.name(),
                            attempt = i + 1,
                            "Fallback channel succeeded"
                        );
                    }
                    return Ok(result);
                }
                Err(e) => {
                    warn!(
                        channel = provider.name(),
                        attempt = i + 1,
                        error = %e,
                        "Channel submission failed, trying next"
                    );
                    last_error = Some(e);
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            GvError::Routing("All fallback channels exhausted".into())
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use gv_types::channel::{ChannelStatus, ProtectionChannel, RebatePolicy};
    use gv_types::risk::{MevRiskScore, RiskLevel};
    use gv_types::transaction::UserTransaction;
    use sf_core::types::chain::{Address, ChainId, TxHash};
    use std::time::Duration;

    struct FailingProvider;

    #[async_trait]
    impl ProtectionChannelProvider for FailingProvider {
        fn name(&self) -> &'static str { "Failing" }
        fn channel(&self) -> ProtectionChannel { ProtectionChannel::Flashbots }
        fn chain(&self) -> ChainId { ChainId::Ethereum }
        fn supports(&self, _: &TransactionType) -> bool { true }
        fn expected_latency(&self) -> Duration { Duration::from_millis(100) }
        fn rebate_policy(&self) -> RebatePolicy { RebatePolicy::None }
        async fn submit(&self, _: &ProtectedTransaction) -> GvResult<SubmissionResult> {
            Err(GvError::Channel("connection refused".into()))
        }
        async fn status(&self) -> GvResult<ChannelStatus> { Ok(ChannelStatus::Offline) }
    }

    struct SucceedingProvider;

    #[async_trait]
    impl ProtectionChannelProvider for SucceedingProvider {
        fn name(&self) -> &'static str { "Succeeding" }
        fn channel(&self) -> ProtectionChannel { ProtectionChannel::MevBlocker }
        fn chain(&self) -> ChainId { ChainId::Ethereum }
        fn supports(&self, _: &TransactionType) -> bool { true }
        fn expected_latency(&self) -> Duration { Duration::from_millis(200) }
        fn rebate_policy(&self) -> RebatePolicy { RebatePolicy::Variable { min: 0.0, max: 0.5 } }
        async fn submit(&self, _: &ProtectedTransaction) -> GvResult<SubmissionResult> {
            Ok(SubmissionResult {
                tx_hash: TxHash("0xabc".into()),
                channel_used: ProtectionChannel::MevBlocker,
                submitted_at: 0,
                estimated_inclusion_blocks: 1,
            })
        }
        async fn status(&self) -> GvResult<ChannelStatus> { Ok(ChannelStatus::Active) }
    }

    fn test_protected_tx() -> ProtectedTransaction {
        ProtectedTransaction {
            inner: UserTransaction {
                chain: ChainId::Ethereum,
                from: Address("0xdead".into()),
                to: Address("0xbeef".into()),
                data: vec![],
                value: 0,
                gas_limit: 21_000,
                nonce: None,
            },
            channel: ProtectionChannel::Flashbots,
            risk_score: MevRiskScore {
                score: 10,
                level: RiskLevel::Low,
                factors: vec![],
            },
            timestamp: 0,
        }
    }

    #[tokio::test]
    async fn fallback_skips_failing_channel() {
        let failing = FailingProvider;
        let succeeding = SucceedingProvider;
        let providers: Vec<&dyn ProtectionChannelProvider> = vec![&failing, &succeeding];
        let tx = test_protected_tx();

        let result = FallbackPolicy::submit_with_fallback(
            &providers,
            &tx,
            &TransactionType::Transfer,
        )
        .await
        .unwrap();

        assert_eq!(result.channel_used, ProtectionChannel::MevBlocker);
    }

    #[tokio::test]
    async fn all_channels_fail_returns_error() {
        let failing = FailingProvider;
        let providers: Vec<&dyn ProtectionChannelProvider> = vec![&failing];
        let tx = test_protected_tx();

        let result = FallbackPolicy::submit_with_fallback(
            &providers,
            &tx,
            &TransactionType::Transfer,
        )
        .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn empty_providers_returns_error() {
        let providers: Vec<&dyn ProtectionChannelProvider> = vec![];
        let tx = test_protected_tx();

        let result = FallbackPolicy::submit_with_fallback(
            &providers,
            &tx,
            &TransactionType::Transfer,
        )
        .await;

        assert!(result.is_err());
    }
}
