use clap::{Parser, Subcommand};

mod commands;

/// Graviton MEV protection engine CLI
#[derive(Parser)]
#[command(name = "graviton", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Protect a transaction through the best available channel
    Protect(commands::protect::ProtectArgs),
    /// Analyze a transaction for MEV risk without submitting
    Analyze(commands::analyze::AnalyzeArgs),
    /// List available protection channels
    Channels(commands::channels::ChannelsArgs),
    /// Show engine status and configuration
    Status,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Protect(args) => commands::protect::run(args).await,
        Commands::Analyze(args) => commands::analyze::run(args).await,
        Commands::Channels(args) => commands::channels::run(args).await,
        Commands::Status => commands::status::run().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn cli_parses_protect() {
        let cli = Cli::try_parse_from([
            "graviton",
            "protect",
            "--chain",
            "ethereum",
            "--from",
            "0xdead",
            "--to",
            "0xbeef",
        ])
        .unwrap();
        assert!(matches!(cli.command, Commands::Protect(_)));
    }

    #[test]
    fn cli_parses_analyze() {
        let cli = Cli::try_parse_from([
            "graviton",
            "analyze",
            "--chain",
            "ethereum",
            "--from",
            "0xdead",
            "--to",
            "0xbeef",
        ])
        .unwrap();
        assert!(matches!(cli.command, Commands::Analyze(_)));
    }

    #[test]
    fn cli_parses_channels() {
        let cli =
            Cli::try_parse_from(["graviton", "channels", "--chain", "ethereum"]).unwrap();
        assert!(matches!(cli.command, Commands::Channels(_)));
    }

    #[test]
    fn cli_parses_status() {
        let cli = Cli::try_parse_from(["graviton", "status"]).unwrap();
        assert!(matches!(cli.command, Commands::Status));
    }

    #[test]
    fn cli_rejects_unknown_command() {
        assert!(Cli::try_parse_from(["graviton", "unknown"]).is_err());
    }

    #[test]
    fn protect_requires_chain_from_to() {
        assert!(Cli::try_parse_from(["graviton", "protect"]).is_err());
    }

    #[test]
    fn protect_with_data_and_value() {
        let cli = Cli::try_parse_from([
            "graviton",
            "protect",
            "--chain",
            "ethereum",
            "--from",
            "0xdead",
            "--to",
            "0xbeef",
            "--value",
            "1000000",
            "--data",
            "0x38ed1739",
        ])
        .unwrap();
        if let Commands::Protect(args) = cli.command {
            assert_eq!(args.value, 1_000_000);
            assert_eq!(args.data.as_deref(), Some("0x38ed1739"));
        } else {
            panic!("expected Protect");
        }
    }

    #[test]
    fn channels_default_shows_all() {
        let cli = Cli::try_parse_from(["graviton", "channels"]).unwrap();
        if let Commands::Channels(args) = cli.command {
            assert!(args.chain.is_none());
        } else {
            panic!("expected Channels");
        }
    }
}
