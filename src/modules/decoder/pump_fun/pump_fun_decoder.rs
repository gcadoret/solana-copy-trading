use crate::entities::trade::types::{TradeAction, TradeStatus};
use crate::kernel::utils::{lamports::Lamports, price::Price};
use crate::modules::decoder::program_decoder::ProgramDecoder;
use crate::modules::decoder::pump_fun::config::{
    ANCHOR_EVENT_CPI, PUMP_FUN_BUY, PUMP_FUN_PROGRAM_ID_PUBKEY, PUMP_FUN_SELL, PUMP_FUN_SELL_V2,
    TRADE_EVENT,
};
use crate::modules::decoder::types::{FilteredInstruction, ParsedInstruction, QuoteFees};
use anyhow::{Context, Result, bail};
use base64::{Engine, engine::general_purpose::STANDARD};
use rust_decimal::{Decimal, prelude::Zero};
use solana_sdk::pubkey::Pubkey;
use yellowstone_grpc_proto::{geyser::SubscribeUpdateTransactionInfo, prelude::TokenBalance};

pub struct PumpFunDecoder;
const BUY_V3: &[u8] = &[7, 5, 29, 196, 245, 23, 101, 80];
const SELL_V3: &[u8] = &[28, 146, 222, 119, 38, 196, 105, 213];
const BUY_EXACT_V3: &[u8] = &[225, 247, 80, 30, 213, 179, 132, 136];
const WSOL: Pubkey = Pubkey::from_str_const("So11111111111111111111111111111111111111112");

impl ProgramDecoder for PumpFunDecoder {
    fn parse_instruction(
        status: &TradeStatus,
        instruction: &FilteredInstruction,
        keys: &[Pubkey],
        pre_tb: &[TokenBalance],
        post_tb: &[TokenBalance],
    ) -> Result<ParsedInstruction> {
        anyhow::ensure!(
            instruction.data.len() >= 24,
            "Pump.fun swap arguments are truncated"
        );
        let accounts = instruction
            .accounts
            .iter()
            .map(|i| {
                keys.get(*i as usize)
                    .copied()
                    .context("Pump.fun account index out of bounds")
            })
            .collect::<Result<Vec<_>>>()?;
        let (mint_index, user_index, is_buy) = Self::swap_layout(instruction.data)?;
        let mint = *accounts
            .get(mint_index)
            .context("Pump.fun mint account is missing")?;
        let wallet = *accounts
            .get(user_index)
            .context("Pump.fun user account is missing")?;
        let token_decimals = Self::get_token_decimals(&mint.to_string(), pre_tb, post_tb)?;
        let quote_mint = if mint_index == 1 {
            *accounts.get(2).context("quote mint missing")?
        } else {
            WSOL
        };
        let quote_decimals = if quote_mint == WSOL {
            9
        } else {
            Self::get_token_decimals(&quote_mint.to_string(), pre_tb, post_tb)?
        };
        let mut quote_amount = Decimal::ZERO;
        let mut quote_fees = QuoteFees::default();
        let action = if is_buy {
            TradeAction::Buy
        } else {
            TradeAction::Sell
        };
        let (mut sol_amount, mut token_amount, mut trade_fee, mut price) = (
            Decimal::zero(),
            Decimal::zero(),
            Decimal::zero(),
            Decimal::zero(),
        );
        if status == &TradeStatus::Success {
            Self::validate_event(&instruction.event, &mint, &wallet, is_buy)?;
            let raw_quantity = u64::from_le_bytes(instruction.event[40..48].try_into()?);
            token_amount = Lamports::lamports_to_decimal(raw_quantity, token_decimals);
            let (amount, fees) = Self::quote_event(&instruction.event, quote_mint, quote_decimals)?;
            quote_amount = amount;
            quote_fees = fees;
            if quote_mint == WSOL {
                sol_amount = quote_amount;
                trade_fee = quote_fees.protocol + quote_fees.creator;
            }
            price = Price::get_price(token_amount, quote_amount)?;
        }
        Ok(ParsedInstruction {
            program_id: PUMP_FUN_PROGRAM_ID_PUBKEY,
            wallet,
            mint,
            action,
            token_amount,
            token_decimals,
            quote_mint,
            quote_decimals,
            quote_amount,
            quote_fees,
            sol_amount,
            price,
            trade_fee,
            accounts,
        })
    }
}

impl PumpFunDecoder {
    pub fn supported_swap(data: &[u8]) -> bool {
        [PUMP_FUN_BUY, PUMP_FUN_SELL, PUMP_FUN_SELL_V2, BUY_V3, SELL_V3, BUY_EXACT_V3]
            .iter()
            .any(|d| data.starts_with(d))
    }

    fn swap_layout(data: &[u8]) -> Result<(usize, usize, bool)> {
        if data.starts_with(BUY_V3) || data.starts_with(BUY_EXACT_V3) {
            Ok((1, 8, true))
        } else if data.starts_with(SELL_V3) {
            Ok((1, 8, false))
        } else if data.starts_with(PUMP_FUN_BUY) {
            Ok((2, 6, true))
        } else if data.starts_with(PUMP_FUN_SELL) {
            Ok((2, 6, false))
        } else if data.starts_with(PUMP_FUN_SELL_V2) {
            Ok((1, 13, false))
        } else {
            bail!("unsupported Pump.fun swap discriminator")
        }
    }

    fn validate_event(bytes: &[u8], mint: &Pubkey, user: &Pubkey, is_buy: bool) -> Result<()> {
        anyhow::ensure!(
            bytes.len() >= 217,
            "Pump.fun TradeEvent missing or truncated (need 217-byte prefix, got {})",
            bytes.len()
        );
        anyhow::ensure!(
            &bytes[..32] == mint.as_ref(),
            "TradeEvent mint does not match instruction mint"
        );
        anyhow::ensure!(
            bytes[48] == u8::from(is_buy),
            "TradeEvent side does not match instruction discriminator"
        );
        anyhow::ensure!(
            &bytes[49..81] == user.as_ref(),
            "TradeEvent user does not match instruction user"
        );
        Ok(())
    }

    pub fn matching_trade_event(
        info: &SubscribeUpdateTransactionInfo,
        keys: &[Pubkey],
        accounts: &[u8],
        data: &[u8],
    ) -> Result<Vec<u8>> {
        let (mint_index, user_index, is_buy) = Self::swap_layout(data)?;
        let account = |index| -> Result<&Pubkey> {
            let key_index = *accounts
                .get(index)
                .context("swap identity account is missing")?;
            keys.get(key_index as usize)
                .context("swap identity account index out of bounds")
        };
        let mint = account(mint_index)?;
        let user = account(user_index)?;
        let meta = info
            .meta
            .as_ref()
            .context("transaction metadata is missing")?;
        let mut events = Vec::new();
        // Pump's Anchor event self-CPI carries the same Borsh payload as Program data.
        for ix in meta.inner_instructions.iter().flat_map(|g| &g.instructions) {
            if keys.get(ix.program_id_index as usize) != Some(&PUMP_FUN_PROGRAM_ID_PUBKEY) {
                continue;
            }
            if let Some(payload) = ix
                .data
                .strip_prefix(ANCHOR_EVENT_CPI)
                .and_then(|b| b.strip_prefix(TRADE_EVENT))
            {
                events.push(payload.to_vec());
            }
        }
        // Only accept Program data emitted while Pump itself is the active program.
        let mut stack = Vec::new();
        for log in &meta.log_messages {
            if let Some(rest) = log.strip_prefix("Program ") {
                if let Some((pid, _)) = rest.split_once(" invoke [") {
                    stack.push(pid);
                } else if rest.ends_with(" success") || rest.contains(" failed:") {
                    stack.pop();
                }
            }
            if stack.last().copied() != Some("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P") {
                continue;
            }
            if let Some(encoded) = log.strip_prefix("Program data: ") {
                let bytes = STANDARD
                    .decode(encoded)
                    .context("invalid Pump.fun Program data base64")?;
                if let Some(payload) = bytes.strip_prefix(TRADE_EVENT) {
                    events.push(payload.to_vec());
                }
            }
        }
        let mut rejected = Vec::new();
        events.retain(
            |event| match Self::validate_event(event, mint, user, is_buy) {
                Ok(()) => true,
                Err(error) => {
                    rejected.push(error.to_string());
                    false
                }
            },
        );
        // The same payload can be emitted through both channels.
        events.sort_unstable();
        events.dedup();
        anyhow::ensure!(
            events.len() == 1,
            "expected one Pump.fun TradeEvent matching instruction user={user}, mint={mint}, is_buy={is_buy}; found {}; rejected event details: {}",
            events.len(),
            if rejected.is_empty() {
                "no rejected payload (missing event or multiple matching events)".into()
            } else {
                rejected.join("; ")
            }
        );
        Ok(events.remove(0))
    }

    // Official Borsh TradeEvent: skip the variable ix_name and Shareholder vector.
    // No quote is inferred from token balance changes or converted to SOL.
    fn quote_event(bytes: &[u8], quote: Pubkey, decimals: u32) -> Result<(Decimal, QuoteFees)> {
        let read = |offset: usize| -> Result<u64> {
            Ok(u64::from_le_bytes(
                bytes
                    .get(offset..offset + 8)
                    .context("truncated TradeEvent quote extension")?
                    .try_into()?,
            ))
        };
        let scale = |raw| Lamports::lamports_to_decimal(raw, decimals);
        let mut fees = QuoteFees {
            protocol: scale(read(161)?),
            creator: scale(read(209)?),
            ..Default::default()
        };
        if bytes.len() == 217 && quote == WSOL {
            return Ok((scale(read(32)?), fees));
        }
        let length = u32::from_le_bytes(
            bytes
                .get(250..254)
                .context("TradeEvent ix_name missing")?
                .try_into()?,
        ) as usize;
        anyhow::ensure!(
            length <= 128,
            "TradeEvent ix_name length exceeds supported bound"
        );
        let after_name = 254 + length;
        fees.cashback = scale(read(after_name + 9)?);
        fees.buyback = scale(read(after_name + 25)?);
        let vector_offset = after_name + 33;
        let count = u32::from_le_bytes(
            bytes
                .get(vector_offset..vector_offset + 4)
                .context("TradeEvent shareholders missing")?
                .try_into()?,
        ) as usize;
        anyhow::ensure!(
            count <= 1000,
            "TradeEvent shareholder count exceeds supported bound"
        );
        let quote_offset = vector_offset + 4 + count * 34;
        let event_quote = Pubkey::try_from(
            bytes
                .get(quote_offset..quote_offset + 32)
                .context("TradeEvent quote mint missing")?,
        )?;
        anyhow::ensure!(
            event_quote == quote || (quote == WSOL && event_quote == Pubkey::default()),
            "TradeEvent quote mint does not match instruction quote"
        );
        fees.holder_rewards = scale(read(quote_offset + 64)?);
        Ok((scale(read(quote_offset + 32)?), fees))
    }
}
