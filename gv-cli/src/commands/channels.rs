use clap::Args;

use gv_router::Graviton;

/// List available protection channels, optionally filtered by chain.
#[derive(Args)]
pub struct ChannelsArgs {
    /// Filter by chain (ethereum, solana, arbitrum, etc.)
    #[arg(long)]
    pub chain: Option<String>,
}

#[allow(clippy::unused_async)]
pub async fn run(args: ChannelsArgs) -> anyhow::Result<()> {
    let gv = Graviton::with_defaults();

    if let Some(chain_str) = &args.chain {
        let chain = super::protect::parse_chain(chain_str)?;
        let channels = gv.channels_for(&chain);
        if channels.is_empty() {
            println!("No channels registered for {chain_str}");
        } else {
            println!("Channels for {chain_str}:");
            for ch in &channels {
                println!("  - {} ({}ms, {:?})", ch.name, ch.latency_ms, ch.status);
            }
        }
    } else {
        let chains = [
            ("ethereum", sf_core::types::chain::ChainId::Ethereum),
            ("solana", sf_core::types::chain::ChainId::Solana),
            ("arbitrum", sf_core::types::chain::ChainId::Arbitrum),
            ("polygon", sf_core::types::chain::ChainId::Polygon),
            ("base", sf_core::types::chain::ChainId::Base),
            ("bsc", sf_core::types::chain::ChainId::Bsc),
            ("avalanche", sf_core::types::chain::ChainId::Avalanche),
        ];
        for (label, chain) in &chains {
            let channels = gv.channels_for(chain);
            if !channels.is_empty() {
                println!("{label}:");
                for ch in &channels {
                    println!("  - {} ({}ms)", ch.name, ch.latency_ms);
                }
            }
        }
    }

    Ok(())
}
