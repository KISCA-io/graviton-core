use async_trait::async_trait;
use gv_types::builder::{BuilderResult, Bundle};
use gv_types::GvResult;

/// Trait that each block builder must implement.
#[async_trait]
pub trait BuilderProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn market_share(&self) -> f64;
    fn supports_tee(&self) -> bool;
    async fn submit_bundle(&self, bundle: &Bundle) -> GvResult<BuilderResult>;
    async fn health(&self) -> GvResult<bool>;
}
