#[path = "../tests/common/mod.rs"]
mod common;
use anyhow::Result;
use copy_trade::{
    modules::decoder::transaction_decoder::TransactionDecoder,
    paper_trading::{engine::*, runtime::source},
};
use rust_decimal::Decimal;
use solana_sdk::pubkey::Pubkey;
use std::str::FromStr;

#[tokio::main]
async fn main() -> Result<()> {
    let public_prices = std::env::args().any(|a| a == "--public-prices");
    let received = if public_prices {
        chrono::Utc::now().timestamp()
    } else {
        100
    };
    let raw = include_str!(
        "../diagnostics/activity-2026-11-16/transactions/2G7fjodseoAf6kkYJd9Cjxb1wB3P6fVoP68TMZe33D7Yc4E1fsZjCPpbR1fL9uPT9DgL5ujVucYYzTPm8mX5pdK6.json"
    );
    let wallet = "6DQAGJT7VZPVBsuG4kn3AvpyHCEi7B2RFFvMZdbqQqqP";
    let tx = common::from_rpc(&serde_json::from_str(raw)?)?;
    let report = TransactionDecoder::diagnose(&tx, &[Pubkey::from_str(wallet)?]);
    let trade = source(
        report
            .trade
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("capture rejected"))?,
        received,
    );
    let mut state = State::new(Settings::default())?;
    state.receive(trade.clone(), &[wallet.into()])?;
    let mut prices: Prices = [
        (USDC, Decimal::ONE),
        (SOL, Decimal::from(100)),
        (trade.mint.as_str(), Decimal::new(2, 5)),
        (trade.quote_mint.as_str(), Decimal::from(7)),
    ]
    .into_iter()
    .map(|(mint, usd)| {
        (
            mint.into(),
            Price {
                usd,
                fetched_at: 102,
                source:
                    "synthetic delayed replay price, NOT a historical profitability measurement"
                        .into(),
            },
        )
    })
    .collect();
    let now = if public_prices {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        prices = copy_trade::paper_trading::prices::fetch(&[
            USDC.into(),
            SOL.into(),
            trade.mint.clone(),
            trade.quote_mint.clone(),
        ])
        .await?;
        chrono::Utc::now().timestamp()
    } else {
        102
    };
    state.settle(now, &prices);
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
        "warning":"Historical source replayed with independent prices; virtual funds only, not historical returns or an executable fill.", "public_prices": public_prices,
        "summary":state.summary(now,&prices),"state":state}))?
    );
    Ok(())
}
