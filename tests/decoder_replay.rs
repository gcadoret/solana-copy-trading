mod common;

use copy_trade::entities::trade::types::TradeAction;
use copy_trade::modules::decoder::diagnostics::{
    DecodeCategory as Category, DecodeCounters, instruction_layout,
};
use copy_trade::modules::decoder::pump_fun::config::{
    PUMP_FUN_PROGRAM_ID_PUBKEY, PUMP_FUN_SELL_V2, PUMP_SWAP_PROGRAM_ID_PUBKEY,
};
use copy_trade::modules::decoder::transaction_decoder::TransactionDecoder;
use serde_json::Value;
use solana_sdk::pubkey::Pubkey;
use std::str::FromStr;
use yellowstone_grpc_proto::geyser::SubscribeUpdateTransaction;

const CUPSEY: &str = "6DQAGJT7VZPVBsuG4kn3AvpyHCEi7B2RFFvMZdbqQqqP";
const OTHER_CONFIGURED: &str = "gVDXhoGbePACvSqN7CZBtQXFW9eyJwsgudPEwSydAkx";
const SELLER: &str = "C5TUkUFKEJnR6XGVgw7dbGrVBEqJMPjk4WfQkg6zC18f";

fn key(s: &str) -> Pubkey {
    Pubkey::from_str(s).unwrap()
}
fn fixture(name: &str) -> SubscribeUpdateTransaction {
    let text = std::fs::read_to_string(format!(
        "{}/tests/fixtures/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    common::from_rpc(&serde_json::from_str::<Value>(&text).unwrap()).unwrap()
}

#[test]
fn real_cpi_sell_v2_belongs_to_c5_and_not_cupsey() {
    let tx = fixture("4bpRNnH");
    assert_eq!(tx.slot, 469893144);
    assert_eq!(
        bs58::encode(&tx.transaction.as_ref().unwrap().signature).into_string(),
        "4bpRNnH6eAiEtCPL5fNwLgmi8N8p1maN4f7VT8WyU26X4bkR1b3zNJAoB7EPqc5bcPw8yUCvUcn5ZSU3DM1L6SjF"
    );
    let report = TransactionDecoder::diagnose(&tx, &[key(SELLER)]);
    assert_eq!(
        report.category,
        Category::ObservedTrade,
        "{:?}",
        report.details
    );
    let trade = report.trade.unwrap();
    assert_eq!(trade.instruction.wallet, key(SELLER));
    assert_eq!(trade.instruction.action, TradeAction::Sell);
    assert_eq!(
        trade.instruction.mint,
        key("A1mB5ybnvUG5bbEjr9HkGao6zxmr7pNQ9wvv7k2npump")
    );
    assert_eq!(trade.instruction.sol_amount.to_string(), "0.298046456");
    assert_eq!(trade.instruction.token_amount.to_string(), "7767620.073187");
    assert_eq!(trade.instruction.trade_fee.to_string(), "0.003725582");
    let report = TransactionDecoder::diagnose(&tx, &[key(CUPSEY), key(OTHER_CONFIGURED)]);
    assert_eq!(report.category, Category::NotTargetOwner);
    assert!(report.trade.is_none());
    assert_eq!(report.filter_wallets, [key(CUPSEY)]);
    assert_eq!(report.details[0].actual_user, Some(key(SELLER)));
    assert!(report.details[0].location.starts_with("inner:"));
}

#[test]
fn all_twelve_logged_transactions_have_deterministic_rejections() {
    let manifest: Value =
        serde_json::from_str(include_str!("../diagnostics/last_12.json")).unwrap();
    let mut counters = DecodeCounters::default();
    for item in manifest.as_array().unwrap() {
        let signature = item["signature"].as_str().unwrap();
        let tx = fixture(signature);
        assert_eq!(tx.slot, item["slot"].as_u64().unwrap());
        let report = TransactionDecoder::diagnose(&tx, &[key(CUPSEY), key(OTHER_CONFIGURED)]);
        assert!(report.trade.is_none(), "{signature}");
        assert_eq!(report.filter_wallets, [key(CUPSEY)]);
        assert_eq!(
            report.category.as_str(),
            item["expected_category"].as_str().unwrap(),
            "{signature}: {:?}",
            report.details
        );
        if let Some(user) = item["expected_user"].as_str() {
            assert_eq!(report.details[0].actual_user, Some(key(user)));
            assert_eq!(
                report.details[0].instruction.as_deref(),
                item["expected_instruction"].as_str()
            );
        }
        counters.record(report.category);
    }
    assert_eq!(counters.total, 12);
    assert_eq!(counters.not_target_owner, 7);
    assert_eq!(counters.not_a_swap, 3);
    assert_eq!(counters.unsupported_program, 2);
    assert_eq!(
        counters.decode_error + counters.observed_trade + counters.unsupported_instruction,
        0
    );
}

#[test]
fn v3_is_decoded_and_pumpswap_remains_explicitly_unsupported() {
    let v3 = fixture(
        "2GEPPNp1AZNumRdiGjwVSQ1QDBvqz6YJJFBUJtkzFQpXA1DwXfMaAaXqEDR8C1cCgrkh7Cu9MsohMMrRed5JQHmo",
    );
    let report =
        TransactionDecoder::diagnose(&v3, &[key("9ET25r6RLyYKwssaxVTv7Rvyy5UCWpDFv9uXEzFGQdVR")]);
    assert_eq!(report.category, Category::ObservedTrade);
    let trade = report.trade.as_ref().unwrap();
    assert_eq!(trade.instruction.quote_amount.to_string(), "4.938271604");
    assert_eq!(trade.instruction.token_amount.to_string(), "65476233.00346");
    assert_eq!(
        report.details[0].instruction.as_deref(),
        Some("buy_exact_quote_in_v3")
    );
    let amm = fixture(
        "3gPPvbpnBVFtiQ9L3LmEKS9DMN9s6Z3ETzbHfJ8CvtkoJ1cNXXa8swMoHywv7bJ6zDwBpadeXMqq8pEvwGAaLXGA",
    );
    let report =
        TransactionDecoder::diagnose(&amm, &[key("4F2R4fPYnTFJtA2mu3UfT8nj6j1QM2ic1bKXVdBXEeGq")]);
    assert_eq!(report.category, Category::UnsupportedProgram);
    assert_eq!(
        report.details[0].instruction.as_deref(),
        Some("multi_hop_swap")
    );
}

#[test]
fn official_layouts_distinguish_programs_and_versions() {
    for (program, disc, name, user_index) in [
        (
            PUMP_FUN_PROGRAM_ID_PUBKEY,
            vec![102, 6, 61, 18, 1, 218, 235, 234],
            "buy",
            6,
        ),
        (
            PUMP_FUN_PROGRAM_ID_PUBKEY,
            vec![51, 230, 133, 164, 1, 127, 131, 173],
            "sell",
            6,
        ),
        (
            PUMP_FUN_PROGRAM_ID_PUBKEY,
            PUMP_FUN_SELL_V2.to_vec(),
            "sell_v2",
            13,
        ),
        (
            PUMP_FUN_PROGRAM_ID_PUBKEY,
            vec![184, 23, 238, 97, 103, 197, 211, 61],
            "buy_v2",
            13,
        ),
        (
            PUMP_FUN_PROGRAM_ID_PUBKEY,
            vec![7, 5, 29, 196, 245, 23, 101, 80],
            "buy_v3",
            8,
        ),
        (
            PUMP_FUN_PROGRAM_ID_PUBKEY,
            vec![28, 146, 222, 119, 38, 196, 105, 213],
            "sell_v3",
            8,
        ),
        (
            PUMP_SWAP_PROGRAM_ID_PUBKEY,
            PUMP_FUN_SELL_V2.to_vec(),
            "sell_v2",
            1,
        ),
    ] {
        let layout = instruction_layout(&program, &disc).unwrap();
        assert_eq!(layout.name, name);
        assert_eq!(layout.user_index, Some(user_index));
    }
}

#[test]
fn missing_metadata_bad_indices_and_unknown_discriminators_are_explicit() {
    let report = TransactionDecoder::diagnose(&SubscribeUpdateTransaction::default(), &[]);
    assert_eq!(report.category, Category::DecodeError);
    let mut tx = fixture("4bpRNnH");
    tx.transaction.as_mut().unwrap().meta = None;
    assert_eq!(
        TransactionDecoder::diagnose(&tx, &[key(SELLER)]).category,
        Category::DecodeError
    );
    let mut tx = fixture("4bpRNnH");
    tx.transaction
        .as_mut()
        .unwrap()
        .meta
        .as_mut()
        .unwrap()
        .inner_instructions[0]
        .instructions[0]
        .program_id_index = 999;
    assert_eq!(
        TransactionDecoder::diagnose(&tx, &[key(SELLER)]).category,
        Category::DecodeError
    );
    let mut tx = fixture("4bpRNnH");
    let info = tx.transaction.as_mut().unwrap();
    let ix = info
        .meta
        .as_mut()
        .unwrap()
        .inner_instructions
        .iter_mut()
        .flat_map(|g| &mut g.instructions)
        .find(|ix| ix.data.starts_with(PUMP_FUN_SELL_V2))
        .unwrap();
    ix.data[..8].fill(0);
    let report = TransactionDecoder::diagnose(&tx, &[key(SELLER)]);
    assert_eq!(report.category, Category::UnsupportedInstruction);
    assert_eq!(report.details[0].discriminator, "0000000000000000");
}

#[test]
fn unrelated_instruction_account_does_not_establish_ownership() {
    let tx = fixture("4bpRNnH");
    let info = tx.transaction.as_ref().unwrap();
    let ix = info
        .meta
        .as_ref()
        .unwrap()
        .inner_instructions
        .iter()
        .flat_map(|g| &g.instructions)
        .find(|ix| ix.data.starts_with(PUMP_FUN_SELL_V2))
        .unwrap();
    let fee_recipient = Pubkey::try_from(
        info.transaction
            .as_ref()
            .unwrap()
            .message
            .as_ref()
            .unwrap()
            .account_keys[ix.accounts[6] as usize]
            .as_slice(),
    )
    .unwrap();
    let report = TransactionDecoder::diagnose(&tx, &[fee_recipient]);
    assert_eq!(report.category, Category::NotTargetOwner);
    assert_eq!(report.details[0].actual_user, Some(key(SELLER)));
}

#[test]
fn missing_or_wrong_user_event_never_produces_a_trade() {
    let mut tx = fixture("4bpRNnH");
    let meta = tx.transaction.as_mut().unwrap().meta.as_mut().unwrap();
    meta.log_messages.clear();
    for ix in meta
        .inner_instructions
        .iter_mut()
        .flat_map(|g| &mut g.instructions)
    {
        if ix
            .data
            .starts_with(copy_trade::modules::decoder::pump_fun::config::ANCHOR_EVENT_CPI)
        {
            // Corrupt the event user without touching the swap instruction.
            ix.data[16 + 49..16 + 81].fill(0);
        }
    }
    let report = TransactionDecoder::diagnose(&tx, &[key(SELLER)]);
    assert_eq!(
        report.category,
        Category::DecodeError,
        "{:?}",
        report.details
    );
    assert!(report.trade.is_none());
}

#[test]
fn configured_gvdx_non_sol_sell_is_observed_with_verified_quote_amounts() {
    let tx = fixture("gVDX-sell-v2");
    let report = TransactionDecoder::diagnose(&tx, &[key(OTHER_CONFIGURED), key(CUPSEY)]);
    assert_eq!(
        report.category,
        Category::ObservedTrade,
        "{:?}",
        report.details
    );
    let trade = report.trade.unwrap();
    let ix = trade.instruction;
    assert_eq!(ix.wallet, key(OTHER_CONFIGURED));
    assert_eq!(ix.action, TradeAction::Sell);
    assert_eq!(
        ix.quote_mint,
        key("XsqE9cRRpzxcGKDXj1BJ7Xmg4GRhZoyY1KpmGSxAWT2")
    );
    assert_eq!(ix.quote_decimals, 8);
    assert_eq!(ix.quote_amount.to_string(), "0.10199863");
    assert_eq!(ix.token_amount.to_string(), "7554762.635697");
    assert_eq!(ix.quote_fees.protocol.to_string(), "0.00096899");
    assert_eq!(ix.quote_fees.creator.to_string(), "0.00101999");
    assert_eq!(ix.quote_fees.buyback.to_string(), "0.00048449");
    assert_eq!(ix.quote_fees.holder_rewards.to_string(), "0.00101999");
    assert_eq!(ix.sol_amount, rust_decimal::Decimal::ZERO);
    assert_eq!(ix.trade_fee, rust_decimal::Decimal::ZERO);
    assert_eq!(trade.slot, 469490243);
    assert_eq!(
        TransactionDecoder::diagnose(&tx, &[key(CUPSEY)]).category,
        Category::NotTargetOwner
    );
}

#[test]
fn cpi_user_is_resolved_from_loaded_writable_addresses() {
    let mut tx = fixture("4bpRNnH");
    let info = tx.transaction.as_mut().unwrap();
    let message = info.transaction.as_mut().unwrap().message.as_mut().unwrap();
    let original_user = message.account_keys[0].clone();
    let new_index = u8::try_from(message.account_keys.len()).unwrap();
    message.account_keys[0] = Pubkey::new_unique().to_bytes().to_vec();
    let meta = info.meta.as_mut().unwrap();
    assert!(meta.loaded_writable_addresses.is_empty() && meta.loaded_readonly_addresses.is_empty());
    meta.loaded_writable_addresses.push(original_user);
    for accounts in message
        .instructions
        .iter_mut()
        .map(|ix| &mut ix.accounts)
        .chain(
            meta.inner_instructions
                .iter_mut()
                .flat_map(|g| &mut g.instructions)
                .map(|ix| &mut ix.accounts),
        )
    {
        for index in accounts {
            if *index == 0 {
                *index = new_index;
            }
        }
    }
    let report = TransactionDecoder::diagnose(&tx, &[key(SELLER)]);
    assert_eq!(
        report.category,
        Category::ObservedTrade,
        "{:?}",
        report.details
    );
    assert_eq!(report.filter_wallets, [key(SELLER)]);
}

#[test]
fn program_data_fallback_is_scoped_to_the_emitting_program() {
    let mut tx = fixture("4bpRNnH");
    let meta = tx.transaction.as_mut().unwrap().meta.as_mut().unwrap();
    for group in &mut meta.inner_instructions {
        group.instructions.retain(|ix| {
            !ix.data
                .starts_with(copy_trade::modules::decoder::pump_fun::config::ANCHOR_EVENT_CPI)
        });
    }
    let report = TransactionDecoder::diagnose(&tx, &[key(SELLER)]);
    assert_eq!(
        report.category,
        Category::ObservedTrade,
        "{:?}",
        report.details
    );
    // Identical Program data under another active program cannot establish a trade.
    let meta = tx.transaction.as_mut().unwrap().meta.as_mut().unwrap();
    for log in &mut meta.log_messages {
        *log = log.replace(
            &PUMP_FUN_PROGRAM_ID_PUBKEY.to_string(),
            "11111111111111111111111111111111",
        );
    }
    let report = TransactionDecoder::diagnose(&tx, &[key(SELLER)]);
    assert_eq!(report.category, Category::DecodeError);
    assert!(report.trade.is_none());
}

#[test]
fn fee_payer_is_not_used_as_swap_owner() {
    let mut tx = fixture("4bpRNnH");
    let info = tx.transaction.as_mut().unwrap();
    let message = info.transaction.as_mut().unwrap().message.as_mut().unwrap();
    let payer = Pubkey::new_unique();
    let original_user = message.account_keys[0].clone();
    let new_index = u8::try_from(message.account_keys.len()).unwrap();
    message.account_keys.push(original_user);
    message.account_keys[0] = payer.to_bytes().to_vec();
    for accounts in message
        .instructions
        .iter_mut()
        .map(|ix| &mut ix.accounts)
        .chain(
            info.meta
                .as_mut()
                .unwrap()
                .inner_instructions
                .iter_mut()
                .flat_map(|g| &mut g.instructions)
                .map(|ix| &mut ix.accounts),
        )
    {
        for index in accounts {
            if *index == 0 {
                *index = new_index;
            }
        }
    }
    let report = TransactionDecoder::diagnose(&tx, &[payer]);
    assert_eq!(report.category, Category::NotTargetOwner);
    assert_eq!(report.details[0].actual_user, Some(key(SELLER)));
    let report = TransactionDecoder::diagnose(&tx, &[key(SELLER)]);
    assert_eq!(
        report.category,
        Category::ObservedTrade,
        "{:?}",
        report.details
    );
}

#[test]
fn multiple_target_swaps_fail_explicitly_and_counters_partition_all_events() {
    let mut tx = fixture("4bpRNnH");
    let meta = tx.transaction.as_mut().unwrap().meta.as_mut().unwrap();
    let swap = meta
        .inner_instructions
        .iter()
        .flat_map(|g| &g.instructions)
        .find(|ix| ix.data.starts_with(PUMP_FUN_SELL_V2))
        .unwrap()
        .clone();
    meta.inner_instructions[0].instructions.push(swap);
    let report = TransactionDecoder::diagnose(&tx, &[key(SELLER)]);
    assert_eq!(report.category, Category::DecodeError);
    assert!(report.trade.is_none());
    assert!(
        report
            .details
            .iter()
            .any(|d| d.reason.contains("multiple target swaps"))
    );
    let mut counters = DecodeCounters::default();
    for category in [
        Category::ObservedTrade,
        Category::NotTargetOwner,
        Category::UnsupportedInstruction,
        Category::UnsupportedProgram,
        Category::NotASwap,
        Category::DecodeError,
    ] {
        counters.record(category);
    }
    assert_eq!(counters.total, 6);
    assert_eq!(
        counters.total,
        counters.observed_trade
            + counters.not_target_owner
            + counters.unsupported_program
            + counters.unsupported_instruction
            + counters.not_a_swap
            + counters.decode_error
    );
}

// Schema replays: no real buy_v3/sell_v3 capture is claimed by these mutations.
#[test]
fn v3_buy_and_sell_layouts_are_replayed_with_event_identity_checks() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let owner = key("9ET25r6RLyYKwssaxVTv7Rvyy5UCWpDFv9uXEzFGQdVR");
    for (discriminator, buy) in [
        (vec![7, 5, 29, 196, 245, 23, 101, 80], true),
        (vec![28, 146, 222, 119, 38, 196, 105, 213], false),
    ] {
        let mut tx = fixture(
            "2GEPPNp1AZNumRdiGjwVSQ1QDBvqz6YJJFBUJtkzFQpXA1DwXfMaAaXqEDR8C1cCgrkh7Cu9MsohMMrRed5JQHmo",
        );
        let info = tx.transaction.as_mut().unwrap();
        for ix in &mut info
            .transaction
            .as_mut()
            .unwrap()
            .message
            .as_mut()
            .unwrap()
            .instructions
        {
            if ix.data.starts_with(&[225, 247, 80, 30, 213, 179, 132, 136]) {
                ix.data[..8].copy_from_slice(&discriminator);
            }
        }
        let meta = info.meta.as_mut().unwrap();
        for ix in meta
            .inner_instructions
            .iter_mut()
            .flat_map(|g| &mut g.instructions)
        {
            if ix
                .data
                .starts_with(copy_trade::modules::decoder::pump_fun::config::ANCHOR_EVENT_CPI)
            {
                ix.data[16 + 48] = u8::from(buy);
            }
        }
        for log in &mut meta.log_messages {
            if let Some(encoded) = log.strip_prefix("Program data: ") {
                let mut bytes = STANDARD.decode(encoded).unwrap();
                if bytes.starts_with(copy_trade::modules::decoder::pump_fun::config::TRADE_EVENT) {
                    bytes[8 + 48] = u8::from(buy);
                    *log = format!("Program data: {}", STANDARD.encode(bytes));
                }
            }
        }
        let report = TransactionDecoder::diagnose(&tx, &[owner]);
        assert_eq!(
            report.category,
            Category::ObservedTrade,
            "{:?}",
            report.details
        );
        assert_eq!(
            report.trade.unwrap().instruction.action,
            if buy {
                TradeAction::Buy
            } else {
                TradeAction::Sell
            }
        );
    }
}

#[test]
fn non_sol_quote_requires_decimals_and_matching_event_quote() {
    let mut tx = fixture("gVDX-sell-v2");
    let meta = tx.transaction.as_mut().unwrap().meta.as_mut().unwrap();
    let quote = "XsqE9cRRpzxcGKDXj1BJ7Xmg4GRhZoyY1KpmGSxAWT2";
    meta.pre_token_balances.retain(|b| b.mint != quote);
    meta.post_token_balances.retain(|b| b.mint != quote);
    let report = TransactionDecoder::diagnose(&tx, &[key(OTHER_CONFIGURED)]);
    assert_eq!(report.category, Category::DecodeError);
    assert!(report.trade.is_none());
    let mut tx = fixture("gVDX-sell-v2");
    let info = tx.transaction.as_mut().unwrap();
    let msg = info.transaction.as_mut().unwrap().message.as_mut().unwrap();
    let ix = info
        .meta
        .as_ref()
        .unwrap()
        .inner_instructions
        .iter()
        .flat_map(|g| &g.instructions)
        .find(|ix| ix.data.starts_with(PUMP_FUN_SELL_V2))
        .unwrap();
    msg.account_keys[ix.accounts[2] as usize] = key("So11111111111111111111111111111111111111112")
        .to_bytes()
        .to_vec();
    let report = TransactionDecoder::diagnose(&tx, &[key(OTHER_CONFIGURED)]);
    assert_eq!(report.category, Category::DecodeError);
    assert!(
        report
            .details
            .iter()
            .any(|d| d.reason.contains("quote mint does not match"))
    );
}
