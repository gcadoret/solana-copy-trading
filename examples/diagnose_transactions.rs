#[path = "../tests/common/mod.rs"]
mod common;

use anyhow::Result;
use copy_trade::modules::decoder::{
    diagnostics::DecodeCounters, transaction_decoder::TransactionDecoder,
};
use serde_json::{Value, json};
use solana_sdk::pubkey::Pubkey;
use std::str::FromStr;

fn main() -> Result<()> {
    let wallets = [
        Pubkey::from_str("6DQAGJT7VZPVBsuG4kn3AvpyHCEi7B2RFFvMZdbqQqqP")?,
        Pubkey::from_str("gVDXhoGbePACvSqN7CZBtQXFW9eyJwsgudPEwSydAkx")?,
    ];
    let mut manifest: Value = serde_json::from_str(include_str!("../diagnostics/last_12.json"))?;
    manifest.as_array_mut().unwrap().push(json!({"signature": "44w8BgrCJ5wJ2z8Pyyb4NUCe6W887FbrXPVuB9mVPJQAYFwaA8bRakSJsYMapjvtNTHVpnDdusBVYZfm1U3jaQER", "fixture": "gVDX-sell-v2"}));
    let mut counters = DecodeCounters::default();
    let mut transactions = Vec::new();
    for item in manifest.as_array().unwrap() {
        let signature = item["signature"].as_str().unwrap();
        let fixture = item["fixture"].as_str().unwrap_or(signature);
        let path = format!(
            "{}/tests/fixtures/{fixture}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let tx = common::from_rpc(&serde_json::from_str::<Value>(&std::fs::read_to_string(
            path,
        )?)?)?;
        let report = TransactionDecoder::diagnose(&tx, &wallets);
        counters.record(report.category);
        let normalized = report.trade.as_ref().map(|tx| {
            let ix = &tx.instruction;
            json!({"wallet": ix.wallet.to_string(), "token": ix.mint.to_string(), "action": ix.action,
                "quantity": ix.token_amount.to_string(), "quote_mint": ix.quote_mint.to_string(),
                "quote_decimals": ix.quote_decimals, "quote_amount": ix.quote_amount.to_string(),
                "fees": {"protocol": ix.quote_fees.protocol.to_string(), "creator": ix.quote_fees.creator.to_string(),
                    "buyback": ix.quote_fees.buyback.to_string(), "holder_rewards": ix.quote_fees.holder_rewards.to_string(),
                    "cashback": ix.quote_fees.cashback.to_string()}, "network_fee_sol": tx.tx_fee.to_string(),
                "signature": bs58::encode(&tx.signature).into_string(), "slot": tx.slot})
        });
        transactions.push(
            json!({"signature": signature, "slot": tx.slot, "category": report.category, "trade": normalized,
            "filter_wallets": report.filter_wallets.iter().map(ToString::to_string).collect::<Vec<_>>(), "details": report.details}),
        );
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"counters": counters, "transactions": transactions}))?
    );
    Ok(())
}
