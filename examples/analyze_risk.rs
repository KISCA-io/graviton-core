//! Example: Analyze MEV risk without submitting a transaction
//!
//! ```bash
//! cargo run --example analyze_risk
//! ```

use gv_router::Graviton;
use gv_types::transaction::UserTransaction;
use sf_core::types::chain::{Address, ChainId};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let graviton = Graviton::with_defaults();

    // Simple ETH transfer (low risk)
    let transfer = UserTransaction {
        chain: ChainId::Ethereum,
        from: Address("0xSender".into()),
        to: Address("0xRecipient".into()),
        data: vec![],
        value: 1_000_000_000_000_000_000,
        gas_limit: 21_000,
        nonce: None,
    };

    let score = graviton.analyze(&transfer).await?;
    println!("ETH Transfer:");
    println!("  Risk score: {}/100", score.score);
    println!("  Risk level: {:?}", score.level);
    println!("  Factors: {:?}", score.factors);

    // DEX swap (higher risk)
    let swap = UserTransaction {
        chain: ChainId::Ethereum,
        from: Address("0xSender".into()),
        to: Address("0x7a250d5630B4cF539739dF2C5dAcb4c659F2488D".into()),
        data: vec![0x38, 0xed, 0x17, 0x39, 0x00],
        value: 5_000_000_000_000_000_000, // 5 ETH
        gas_limit: 300_000,
        nonce: None,
    };

    let score = graviton.analyze(&swap).await?;
    println!("\nUniswap V2 Swap:");
    println!("  Risk score: {}/100", score.score);
    println!("  Risk level: {:?}", score.level);
    println!("  Factors: {:?}", score.factors);

    Ok(())
}
