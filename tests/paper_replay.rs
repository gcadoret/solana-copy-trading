mod common;
use copy_trade::{
    modules::decoder::transaction_decoder::TransactionDecoder,
    paper_trading::{engine::*, runtime::source},
};
use rust_decimal::Decimal;
use std::{path::Path, str::FromStr};

#[test]
fn genuine_cupsey_buy_enters_virtual_ledger_with_independent_deterministic_prices() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("diagnostics/activity-2026-11-16/transactions/2G7fjodseoAf6kkYJd9Cjxb1wB3P6fVoP68TMZe33D7Yc4E1fsZjCPpbR1fL9uPT9DgL5ujVucYYzTPm8mX5pdK6.json");
    let raw = std::fs::read_to_string(path).unwrap();
    let tx = common::from_rpc(&serde_json::from_str(&raw).unwrap()).unwrap();
    let wallet = "6DQAGJT7VZPVBsuG4kn3AvpyHCEi7B2RFFvMZdbqQqqP";
    let report = TransactionDecoder::diagnose(
        &tx,
        &[solana_sdk::pubkey::Pubkey::from_str(wallet).unwrap()],
    );
    let event = source(report.trade.as_ref().unwrap(), 100);
    assert!(event.buy);
    assert_eq!(event.wallet, wallet);
    let mut state = State::new(Settings::default()).unwrap();
    state.receive(event.clone(), &[wallet.into()]).unwrap();
    let prices: Prices = [
        (USDC, Decimal::ONE),
        (SOL, Decimal::from(100)),
        (event.mint.as_str(), Decimal::new(2, 5)),
        (event.quote_mint.as_str(), Decimal::from(7)),
    ]
    .into_iter()
    .map(|(mint, usd)| {
        (
            mint.into(),
            Price {
                usd,
                fetched_at: 102,
                source: "synthetic independent delayed replay price, not historical profitability"
                    .into(),
            },
        )
    })
    .collect();
    state.settle(102, &prices);
    assert_eq!(state.orders[&event.key()].status, "FILLED");
    assert!(state.summary(102, &prices).reliable);
    assert_eq!(state.cash, Decimal::new(9747495, 4));
}

#[test]
fn two_distinct_cpi_swaps_have_distinct_durable_instruction_keys() {
    use copy_trade::modules::decoder::pump_fun::config::{ANCHOR_EVENT_CPI, PUMP_FUN_SELL_V2};
    use yellowstone_grpc_proto::prelude::{TokenBalance, UiTokenAmount};
    let raw = include_str!("fixtures/4bpRNnH.json");
    let mut tx = common::from_rpc(&serde_json::from_str(raw).unwrap()).unwrap();
    let info = tx.transaction.as_mut().unwrap();
    let mint = solana_sdk::pubkey::Pubkey::new_unique();
    let message = info.transaction.as_mut().unwrap().message.as_mut().unwrap();
    let index = u8::try_from(message.account_keys.len()).unwrap();
    message.account_keys.push(mint.to_bytes().to_vec());
    let meta = info.meta.as_mut().unwrap();
    let mut swap = meta
        .inner_instructions
        .iter()
        .flat_map(|g| &g.instructions)
        .find(|ix| ix.data.starts_with(PUMP_FUN_SELL_V2))
        .unwrap()
        .clone();
    swap.accounts[1] = index;
    let mut event = meta
        .inner_instructions
        .iter()
        .flat_map(|g| &g.instructions)
        .find(|ix| ix.data.starts_with(ANCHOR_EVENT_CPI))
        .unwrap()
        .clone();
    event.data[16..48].copy_from_slice(mint.as_ref());
    meta.inner_instructions[0]
        .instructions
        .extend([swap, event]);
    meta.post_token_balances.push(TokenBalance {
        mint: mint.to_string(),
        ui_token_amount: Some(UiTokenAmount { decimals: 6, ..Default::default() }),
        ..Default::default()
    });
    let owner =
        solana_sdk::pubkey::Pubkey::from_str("C5TUkUFKEJnR6XGVgw7dbGrVBEqJMPjk4WfQkg6zC18f")
            .unwrap();
    let report = TransactionDecoder::diagnose(&tx, &[owner]);
    assert_eq!(report.trades.len(), 2, "{:?}", report.details);
    let one = source(&report.trades[0], 100);
    let two = source(&report.trades[1], 100);
    assert_ne!(one.key(), two.key());
    assert_eq!(one.signature, two.signature);
}
