use gv_types::builder::{BuilderResult, Bundle};
use gv_types::{GvError, GvResult};

use crate::tip_optimizer::TipOptimizer;
use crate::traits::BuilderProvider;

/// Fans out bundle submissions to all registered builders concurrently.
pub struct BuilderFanout {
    builders: Vec<Box<dyn BuilderProvider>>,
}

impl BuilderFanout {
    pub fn new(builders: Vec<Box<dyn BuilderProvider>>) -> Self {
        Self { builders }
    }

    /// Submits the bundle to every registered builder concurrently.
    pub async fn submit_to_all(&self, bundle: &Bundle) -> Vec<GvResult<BuilderResult>> {
        let futures: Vec<_> = self
            .builders
            .iter()
            .map(|b| b.submit_bundle(bundle))
            .collect();
        futures::future::join_all(futures).await
    }

    /// Calculates a dynamic tip, then submits to all builders.
    /// Only returns successful submissions.
    pub async fn submit_with_tip(
        &self,
        bundle: &Bundle,
        min_profit: u64,
    ) -> GvResult<Vec<BuilderResult>> {
        let median = bundle.tip;
        let tip = TipOptimizer::calculate_tip(u128::from(min_profit), median, u128::MAX);
        let tipped_bundle = Bundle {
            transactions: bundle.transactions.clone(),
            tip,
            target_block: bundle.target_block,
        };

        let results = self.submit_to_all(&tipped_bundle).await;
        let successes: Vec<BuilderResult> = results.into_iter().filter_map(Result::ok).collect();

        if successes.is_empty() {
            return Err(GvError::Builder(
                "all builder submissions failed".to_string(),
            ));
        }

        Ok(successes)
    }
}
