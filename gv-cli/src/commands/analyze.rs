use clap::Args;

use gv_router::Graviton;
use gv_types::transaction::UserTransaction;
use sf_core::types::chain::Address;

/// Analyze a transaction for MEV risk without submitting it.
#[derive(Args)]
pub struct AnalyzeArgs {
    /// Target chain
    #[arg(long)]
    pub chain: String,

    /// Sender address
    #[arg(long)]
    pub from: String,

    /// Recipient address
    #[arg(long)]
    pub to: String,

    /// Transaction value in wei/lamports
    #[arg(long, default_value = "0")]
    pub value: u128,

    /// Hex-encoded calldata
    #[arg(long)]
    pub data: Option<String>,

    /// Gas limit
    #[arg(long, default_value = "21000")]
    pub gas_limit: u64,
}

pub async fn run(args: AnalyzeArgs) -> anyhow::Result<()> {
    let chain = super::protect::parse_chain(&args.chain)?;
    let data = args
        .data
        .as_deref()
        .map(super::protect::decode_hex)
        .transpose()?
        .unwrap_or_default();

    let tx = UserTransaction {
        chain,
        from: Address(args.from),
        to: Address(args.to),
        data,
        value: args.value,
        gas_limit: args.gas_limit,
        nonce: None,
    };

    let gv = Graviton::with_defaults();
    match gv.analyze(&tx).await {
        Ok(score) => {
            println!("{}", serde_json::to_string_pretty(&score)?);
        }
        Err(e) => {
            eprintln!("Analysis failed: {e}");
            std::process::exit(1);
        }
    }

    Ok(())
}
