use crate::entities::trade::types::{TradeAction, TradeStatus};
use rust_decimal::Decimal;
use solana_sdk::pubkey::Pubkey;

#[derive(Debug)]
pub struct FilteredInstruction<'a> {
    pub accounts: &'a [u8],
    pub data: &'a [u8],
    pub event: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ParsedTransaction {
    pub instruction_path: String,
    pub status: TradeStatus,
    pub signature: Vec<u8>,
    pub instruction: ParsedInstruction,
    pub tx_fee: Decimal,
    pub slot: i32,
    pub priority_fee: u64,
}

#[derive(Debug, Default, Clone)]
pub struct QuoteFees {
    pub protocol: Decimal,
    pub creator: Decimal,
    pub buyback: Decimal,
    pub holder_rewards: Decimal,
    pub cashback: Decimal,
}

#[derive(Debug, Clone)]
pub struct ParsedInstruction {
    pub program_id: Pubkey,
    pub wallet: Pubkey,
    pub mint: Pubkey,
    pub action: TradeAction,
    pub token_amount: Decimal,
    pub token_decimals: u32,
    pub quote_mint: Pubkey,
    pub quote_decimals: u32,
    pub quote_amount: Decimal,
    pub quote_fees: QuoteFees,
    // Legacy SOL-only projection: zero for non-SOL quotes. Observer logs use quote fields.
    pub sol_amount: Decimal,
    pub price: Decimal,
    pub trade_fee: Decimal,
    pub accounts: Vec<Pubkey>,
}
