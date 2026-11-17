use crate::entities::trade::types::TradeStatus;
use crate::kernel::cache::priority_fee_cache::PriorityFeeCache;
use crate::kernel::utils::lamports::Lamports;
use crate::modules::decoder::config::FILTER_WALLETS;
use crate::modules::decoder::diagnostics::{
    DecodeCategory, DecodeReport, InstructionDiagnostic, instruction_layout,
};
use crate::modules::decoder::program_decoder::ProgramDecoder;
use crate::modules::decoder::pump_fun::config::{
    ANCHOR_EVENT_CPI, PUMP_FUN_PROGRAM_ID_PUBKEY, PUMP_SWAP_PROGRAM_ID_PUBKEY,
};
use crate::modules::decoder::pump_fun::pump_fun_decoder::PumpFunDecoder;
use crate::modules::decoder::types::{FilteredInstruction, ParsedTransaction};
use anyhow::{Context, Result, bail};
use solana_sdk::pubkey::Pubkey;
use yellowstone_grpc_proto::geyser::{SubscribeUpdateTransaction, SubscribeUpdateTransactionInfo};

pub struct TransactionDecoder;

impl TransactionDecoder {
    // Compatibility entry point; the stream uses diagnose so no rejection is silent.
    pub fn decode(transaction: &SubscribeUpdateTransaction) -> Result<Option<ParsedTransaction>> {
        let wallets: Vec<_> = FILTER_WALLETS.iter().map(|w| *w.key()).collect();
        let report = Self::diagnose(transaction, &wallets);
        if report.category == DecodeCategory::DecodeError {
            bail!("{:?}", report.details);
        }
        Ok(report.trade)
    }

    pub fn diagnose(transaction: &SubscribeUpdateTransaction, wallets: &[Pubkey]) -> DecodeReport {
        let mut report = DecodeReport {
            category: DecodeCategory::NotASwap,
            filter_wallets: Vec::new(),
            details: Vec::new(),
            trade: None,
            trades: Vec::new(),
        };
        if let Err(error) = Self::inspect(transaction, wallets, &mut report) {
            report.details.push(InstructionDiagnostic {
                category: DecodeCategory::DecodeError,
                location: "transaction".into(),
                program: None,
                discriminator: String::new(),
                instruction: None,
                actual_user: None,
                reason: format!("{error:#}"),
            });
            report.trade = None;
            report.trades.clear();
            for detail in &mut report.details {
                if detail.category == DecodeCategory::ObservedTrade {
                    detail.category = DecodeCategory::DecodeError;
                    detail.reason = "transaction rejected because decoding was incomplete".into();
                }
            }
        }
        report.category = report
            .details
            .iter()
            .map(|d| d.category)
            .max_by_key(|c| c.priority())
            .unwrap_or(DecodeCategory::NotASwap);
        report
    }

    fn inspect(
        update: &SubscribeUpdateTransaction,
        wallets: &[Pubkey],
        report: &mut DecodeReport,
    ) -> Result<()> {
        let info = update
            .transaction
            .as_ref()
            .context("missing transaction info")?;
        let keys = Self::get_account_keys(info)?;
        report.filter_wallets = wallets
            .iter()
            .copied()
            .filter(|w| keys.contains(w))
            .collect();
        report.filter_wallets.sort_unstable();
        report.filter_wallets.dedup();
        let meta = info.meta.as_ref().context("missing transaction metadata")?;
        let message = info
            .transaction
            .as_ref()
            .and_then(|t| t.message.as_ref())
            .context("missing transaction message")?;
        let status = if meta.err.is_none() {
            TradeStatus::Success
        } else {
            TradeStatus::Failed
        };
        let mut instructions = Vec::new();
        for (index, ix) in message.instructions.iter().enumerate() {
            instructions.push((
                format!("outer:{index}"),
                ix.program_id_index,
                ix.accounts.as_slice(),
                ix.data.as_slice(),
            ));
            for group in meta
                .inner_instructions
                .iter()
                .filter(|g| g.index as usize == index)
            {
                for (inner_index, ix) in group.instructions.iter().enumerate() {
                    instructions.push((
                        format!("inner:{index}:{inner_index}"),
                        ix.program_id_index,
                        ix.accounts.as_slice(),
                        ix.data.as_slice(),
                    ));
                }
            }
        }
        anyhow::ensure!(
            meta.inner_instructions
                .iter()
                .all(|g| (g.index as usize) < message.instructions.len()),
            "inner instruction group refers to a missing outer instruction"
        );
        let mut recognized_program = false;
        let mut used_events = std::collections::HashSet::new();
        for (location, program_index, accounts, data) in &instructions {
            let program = *keys
                .get(*program_index as usize)
                .context("program index out of bounds")?;
            anyhow::ensure!(
                accounts.iter().all(|i| (*i as usize) < keys.len()),
                "{location}: instruction account index out of bounds (program {program})"
            );
            if program != PUMP_FUN_PROGRAM_ID_PUBKEY && program != PUMP_SWAP_PROGRAM_ID_PUBKEY {
                continue;
            }
            recognized_program = true;
            // Anchor self-CPI event envelopes are metadata, not extra swaps.
            if data.starts_with(ANCHOR_EVENT_CPI) {
                continue;
            }
            let layout = instruction_layout(&program, data);
            let mut detail = InstructionDiagnostic {
                category: DecodeCategory::UnsupportedInstruction,
                location: location.clone(),
                program: Some(program),
                discriminator: data.iter().take(8).map(|b| format!("{b:02x}")).collect(),
                instruction: layout.map(|l| l.name.clone()),
                actual_user: None,
                reason: "discriminator absent from the pinned official IDL".into(),
            };
            let decoded: Result<()> = (|| {
                anyhow::ensure!(data.len() >= 8, "instruction discriminator is truncated");
                let Some(layout) = layout else { return Ok(()) };
                if let Some(index) = layout.user_index {
                    detail.actual_user = Some(
                        keys[*accounts.get(index).context("IDL user account is missing")? as usize],
                    );
                }
                if !layout.is_swap {
                    detail.category = DecodeCategory::NotASwap;
                    detail.reason = format!(
                        "{} is a non-swap instruction in the official IDL",
                        layout.name
                    );
                    return Ok(());
                }
                let supported_program = program == PUMP_FUN_PROGRAM_ID_PUBKEY;
                let supported_instruction = PumpFunDecoder::supported_swap(data);
                let capability = if !supported_program {
                    "PumpSwap amount/event decoding is unsupported"
                } else if !supported_instruction {
                    "instruction amount/event decoding is unsupported"
                } else {
                    "instruction decoder available"
                };
                if detail
                    .actual_user
                    .is_some_and(|user| !wallets.contains(&user))
                {
                    detail.category = DecodeCategory::NotTargetOwner;
                    detail.reason = format!(
                        "IDL user is not monitored; global accounts and fee payer do not establish ownership; {capability}"
                    );
                    return Ok(());
                }
                if !supported_program || !supported_instruction {
                    detail.category = if supported_program {
                        DecodeCategory::UnsupportedInstruction
                    } else {
                        DecodeCategory::UnsupportedProgram
                    };
                    detail.reason = capability.into();
                    return Ok(());
                }
                anyhow::ensure!(
                    detail.actual_user.is_some(),
                    "supported swap has no IDL user field"
                );
                let event = if status == TradeStatus::Success {
                    PumpFunDecoder::matching_trade_event(info, &keys, accounts, data)?
                } else {
                    Vec::new()
                };
                anyhow::ensure!(
                    used_events.insert(event.clone()),
                    "multiple target swaps share an ambiguous event"
                );
                let instruction = PumpFunDecoder::parse_instruction(
                    &status,
                    &FilteredInstruction { accounts, data, event },
                    &keys,
                    &meta.pre_token_balances,
                    &meta.post_token_balances,
                )?;
                report.trade = Some(ParsedTransaction {
                    instruction_path: location.clone(),
                    status,
                    signature: info.signature.clone(),
                    instruction,
                    tx_fee: Lamports::lamports_to_decimal(meta.fee, 9),
                    slot: update.slot as i32,
                    priority_fee: PriorityFeeCache::get(),
                });
                report.trades.push(report.trade.as_ref().unwrap().clone());
                detail.category = DecodeCategory::ObservedTrade;
                detail.reason = "swap user matches a monitored wallet and event identity matches the instruction".into();
                Ok(())
            })();
            if let Err(error) = decoded {
                detail.category = DecodeCategory::DecodeError;
                detail.reason = format!("{error:#}");
            }
            report.details.push(detail);
        }
        if !recognized_program {
            // Log actual invocations, not program IDs merely present in global keys.
            for (location, index, _, data) in instructions {
                report.details.push(InstructionDiagnostic {
                    category: DecodeCategory::UnsupportedProgram, location, program: keys.get(index as usize).copied(),
                    discriminator: data.iter().take(8).map(|b| format!("{b:02x}")).collect(), instruction: None, actual_user: None,
                    reason: "no Pump.fun or PumpSwap invocation; account_required only proves a global key is present".into(),
                });
            }
        }
        if report.details.is_empty() {
            report.details.push(InstructionDiagnostic {
                category: DecodeCategory::NotASwap,
                location: "transaction".into(),
                program: None,
                discriminator: String::new(),
                instruction: None,
                actual_user: None,
                reason: "no swap instruction (only event envelopes or no instructions)".into(),
            });
        }
        if report
            .details
            .iter()
            .any(|d| d.category == DecodeCategory::DecodeError)
        {
            report.trade = None;
            report.trades.clear();
            for d in &mut report.details {
                if d.category == DecodeCategory::ObservedTrade {
                    d.category = DecodeCategory::DecodeError;
                    d.reason =
                        "transaction rejected because another instruction could not be decoded"
                            .into();
                }
            }
        }
        if report.trades.len() != 1 {
            report.trade = None;
        }
        Ok(())
    }

    fn get_account_keys(info: &SubscribeUpdateTransactionInfo) -> Result<Vec<Pubkey>> {
        let message = info
            .transaction
            .as_ref()
            .and_then(|t| t.message.as_ref())
            .context("missing transaction message")?;
        let mut keys = message
            .account_keys
            .iter()
            .map(|k| Pubkey::try_from(k.as_slice()))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if let Some(meta) = &info.meta {
            for key in meta
                .loaded_writable_addresses
                .iter()
                .chain(&meta.loaded_readonly_addresses)
            {
                keys.push(Pubkey::try_from(key.as_slice())?);
            }
        }
        Ok(keys)
    }
}
