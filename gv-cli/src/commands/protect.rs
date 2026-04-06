use clap::Args;

use gv_router::Graviton;
use gv_types::transaction::UserTransaction;
use sf_core::types::chain::{Address, ChainId};

/// Protect a transaction through the best available channel.
#[derive(Args)]
pub struct ProtectArgs {
    /// Target chain (ethereum, solana, arbitrum, polygon, base, bsc, avalanche)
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

    /// Hex-encoded calldata (e.g. 0x38ed1739...)
    #[arg(long)]
    pub data: Option<String>,

    /// Gas limit
    #[arg(long, default_value = "21000")]
    pub gas_limit: u64,
}

pub async fn run(args: ProtectArgs) -> anyhow::Result<()> {
    let chain = parse_chain(&args.chain)?;
    let data = args
        .data
        .as_deref()
        .map(decode_hex)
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

    let mut gv = Graviton::with_defaults();
    match gv.protect(tx).await {
        Ok(result) => {
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Err(e) => {
            eprintln!("Protection failed: {e}");
            std::process::exit(1);
        }
    }

    Ok(())
}

pub fn parse_chain(s: &str) -> anyhow::Result<ChainId> {
    match s.to_lowercase().as_str() {
        "ethereum" | "eth" => Ok(ChainId::Ethereum),
        "solana" | "sol" => Ok(ChainId::Solana),
        "arbitrum" | "arb" => Ok(ChainId::Arbitrum),
        "polygon" | "matic" => Ok(ChainId::Polygon),
        "base" => Ok(ChainId::Base),
        "bsc" | "bnb" => Ok(ChainId::Bsc),
        "avalanche" | "avax" => Ok(ChainId::Avalanche),
        other => anyhow::bail!("Unknown chain: {other}"),
    }
}

pub fn decode_hex(s: &str) -> anyhow::Result<Vec<u8>> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    if s.len() % 2 != 0 {
        anyhow::bail!("Hex string has odd length");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(Into::into))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_known_chains() {
        assert!(matches!(parse_chain("ethereum").unwrap(), ChainId::Ethereum));
        assert!(matches!(parse_chain("eth").unwrap(), ChainId::Ethereum));
        assert!(matches!(parse_chain("solana").unwrap(), ChainId::Solana));
        assert!(matches!(parse_chain("arbitrum").unwrap(), ChainId::Arbitrum));
        assert!(matches!(parse_chain("polygon").unwrap(), ChainId::Polygon));
        assert!(matches!(parse_chain("base").unwrap(), ChainId::Base));
        assert!(matches!(parse_chain("bsc").unwrap(), ChainId::Bsc));
        assert!(matches!(parse_chain("avalanche").unwrap(), ChainId::Avalanche));
    }

    #[test]
    fn parse_unknown_chain_fails() {
        assert!(parse_chain("unknown").is_err());
    }

    #[test]
    fn decode_hex_basic() {
        assert_eq!(decode_hex("0x0102ff").unwrap(), vec![0x01, 0x02, 0xff]);
        assert_eq!(decode_hex("abcd").unwrap(), vec![0xab, 0xcd]);
    }

    #[test]
    fn decode_hex_empty() {
        assert_eq!(decode_hex("0x").unwrap(), Vec::<u8>::new());
        assert_eq!(decode_hex("").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn decode_hex_odd_length_fails() {
        assert!(decode_hex("0xabc").is_err());
    }
}
