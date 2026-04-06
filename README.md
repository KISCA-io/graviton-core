# Graviton Core

**Open-source MEV-aware execution engine.** Route transactions through private channels that sandwich bots cannot see.

[![Crates.io](https://img.shields.io/crates/v/gv-router.svg)](https://crates.io/crates/gv-router)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

## Why Graviton?

A single operator — [jaredfromsubway.eth](https://etherscan.io/address/0xae2Fc483527B8EF99EB5D9B44875F005ba1FaE13) — has extracted **$22M+** from **106,000+ victims** through sandwich attacks. Graviton makes this impossible.

## Quick Start

```rust
use gv_router::Graviton;
use gv_types::transaction::UserTransaction;

let mut graviton = Graviton::with_defaults();

// Protect a transaction
let result = graviton.protect(UserTransaction {
    chain: ChainId::Ethereum,
    from: Address("0x...".into()),
    to: Address("0x7a250d5630B4cF539739dF2C5dAcb4c659F2488D".into()), // Uniswap V2
    data: swap_calldata,
    value: 1_000_000_000_000_000_000, // 1 ETH
    gas_limit: 300_000,
    nonce: None,
}).await?;

println!("Protected via: {}", result.channel_used);
println!("Risk score: {}/100", result.risk_score.score);
println!("Estimated savings: ${:.2}", result.estimated_savings_usd);
```

## Architecture

```
gv-types        Core types (transactions, channels, risk scores)
gv-channels     10 protection channel implementations
gv-intents      Intent protocol engine (UniswapX, CoW, Across)
gv-builders     Multi-builder bundle submission
gv-simulation   REVM-based MEV risk analysis
gv-router       Main routing engine (this is the public API)
gv-cli          Command-line interface
```

## Supported Channels

| Channel | Chain | Protection | Rebates |
|---------|-------|-----------|---------|
| Flashbots Protect | Ethereum | Private mempool | No |
| MEV Blocker | Ethereum | Private + auction | ~90% |
| MEV-Share | Ethereum | Partial sharing | Configurable |
| UniswapX | ETH, ARB, BASE, OP, POLY | Intent-based (zero MEV) | Price improvement |
| CoW Protocol | Ethereum, Arbitrum | Batch auction (zero MEV) | Surplus |
| Jito | Solana | Bundle submission | No |
| Timeboost | Arbitrum | Sealed-bid auction | No |
| FastLane | Polygon | MEV-aware sequencing | No |
| Sequencer | Base, OP | Private sequencer | No |

## CLI

```bash
# Analyze MEV risk
graviton analyze --chain ethereum --to 0x7a250d... --data 0x38ed1739...

# Protect a transaction
graviton protect --chain ethereum --from 0x... --to 0x... --data 0x... --value 1000000000000000000

# List available channels
graviton channels --chain ethereum
```

## License

MIT — free for everyone. MEV protection is a public good.

Built by [KISCA](https://kisca.io) — Intelligence. Protection. Elimination.
