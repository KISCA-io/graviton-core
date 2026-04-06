use gv_types::error::{GvError, GvResult};
use serde::{Deserialize, Serialize};
use tracing::info;

/// Manages forked mainnet state for simulation.
///
/// In production this will hold REVM `CacheDB` state forked from a specific
/// block via the configured RPC endpoint. Currently tracks fork metadata and
/// validates block numbers.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ForkManager {
    rpc_url: String,
    fork_block: Option<u64>,
}

impl ForkManager {
    #[must_use]
    pub fn new(rpc_url: String) -> Self {
        Self {
            rpc_url,
            fork_block: None,
        }
    }

    /// Create a fork at the specified block number.
    ///
    /// TODO: Once REVM is integrated, this will fetch state from the RPC
    /// endpoint and populate a `CacheDB` for local execution.
    #[allow(clippy::unused_async)] // Will await RPC state fetching once REVM is integrated
    pub async fn create_fork(&mut self, block_number: u64) -> GvResult<()> {
        if block_number == 0 {
            return Err(GvError::Simulation(
                "cannot fork at genesis block".into(),
            ));
        }

        info!(
            block = block_number,
            rpc = %self.rpc_url,
            "creating fork at block"
        );

        self.fork_block = Some(block_number);
        Ok(())
    }

    /// Returns the current fork block number, if a fork has been created.
    #[must_use]
    pub fn current_block(&self) -> Option<u64> {
        self.fork_block
    }

    /// Returns the configured RPC URL.
    #[must_use]
    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_fork_has_no_block() {
        let fm = ForkManager::new("http://localhost:8545".into());
        assert!(fm.current_block().is_none());
    }

    #[tokio::test]
    async fn create_fork_sets_block() {
        let mut fm = ForkManager::new("http://localhost:8545".into());
        fm.create_fork(19_000_000).await.unwrap();
        assert_eq!(fm.current_block(), Some(19_000_000));
    }

    #[tokio::test]
    async fn create_fork_at_genesis_fails() {
        let mut fm = ForkManager::new("http://localhost:8545".into());
        assert!(fm.create_fork(0).await.is_err());
    }

    #[tokio::test]
    async fn fork_can_be_updated() {
        let mut fm = ForkManager::new("http://localhost:8545".into());
        fm.create_fork(18_000_000).await.unwrap();
        assert_eq!(fm.current_block(), Some(18_000_000));
        fm.create_fork(19_000_000).await.unwrap();
        assert_eq!(fm.current_block(), Some(19_000_000));
    }

    #[test]
    fn rpc_url_accessor() {
        let fm = ForkManager::new("https://eth.example.com".into());
        assert_eq!(fm.rpc_url(), "https://eth.example.com");
    }
}
