use crate::modules::decoder::types::ParsedTransaction;
use serde::{Deserialize, Serialize};
use solana_sdk::pubkey::Pubkey;
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DecodeCategory {
    ObservedTrade,
    NotTargetOwner,
    UnsupportedProgram,
    UnsupportedInstruction,
    NotASwap,
    DecodeError,
}

impl DecodeCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ObservedTrade => "OBSERVED_TRADE",
            Self::NotTargetOwner => "NOT_TARGET_OWNER",
            Self::UnsupportedProgram => "UNSUPPORTED_PROGRAM",
            Self::UnsupportedInstruction => "UNSUPPORTED_INSTRUCTION",
            Self::NotASwap => "NOT_A_SWAP",
            Self::DecodeError => "DECODE_ERROR",
        }
    }

    // A transaction has exactly one category. Owner mismatch takes precedence
    // over missing support when the official layout identifies the real user.
    pub fn priority(self) -> u8 {
        match self {
            Self::ObservedTrade => 6,
            Self::DecodeError => 5,
            Self::NotTargetOwner => 4,
            Self::UnsupportedInstruction => 3,
            Self::UnsupportedProgram => 2,
            Self::NotASwap => 1,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct InstructionDiagnostic {
    pub category: DecodeCategory,
    pub location: String,
    #[serde(serialize_with = "serialize_optional_pubkey")]
    pub program: Option<Pubkey>,
    pub discriminator: String,
    pub instruction: Option<String>,
    #[serde(serialize_with = "serialize_optional_pubkey")]
    pub actual_user: Option<Pubkey>,
    pub reason: String,
}

pub struct DecodeReport {
    pub trades: Vec<ParsedTransaction>,
    pub category: DecodeCategory,
    // Intersection with resolved static + ALT account keys; never ownership evidence.
    pub filter_wallets: Vec<Pubkey>,
    pub details: Vec<InstructionDiagnostic>,
    pub trade: Option<ParsedTransaction>,
}

impl DecodeReport {
    pub fn log(&self, signature: &str, slot: u64) {
        tracing::debug!(
            signature, slot, category = self.category.as_str(),
            filter_wallets = ?self.filter_wallets,
            "Yellowstone transaction classified"
        );
        for detail in &self.details {
            if detail.category == DecodeCategory::ObservedTrade {
                continue;
            }
            tracing::debug!(
                signature, slot, category = detail.category.as_str(),
                transaction_category = self.category.as_str(),
                filter_wallets = ?self.filter_wallets,
                actual_user = ?detail.actual_user, program = ?detail.program,
                discriminator = detail.discriminator, instruction = ?detail.instruction,
                location = detail.location, reason = detail.reason,
                "Ignored Yellowstone instruction"
            );
        }
    }
}

#[derive(Deserialize)]
pub struct InstructionLayout {
    #[serde(deserialize_with = "deserialize_pubkey")]
    pub program: Pubkey,
    pub name: String,
    pub discriminator: [u8; 8],
    pub user_index: Option<usize>,
    pub is_swap: bool,
}

#[derive(Deserialize)]
struct LayoutSnapshot {
    instructions: Vec<InstructionLayout>,
}

fn deserialize_pubkey<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Pubkey, D::Error> {
    let address = String::deserialize(deserializer)?;
    address.parse().map_err(serde::de::Error::custom)
}

fn serialize_optional_pubkey<S: serde::Serializer>(
    key: &Option<Pubkey>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    key.map(|k| k.to_string()).serialize(serializer)
}

static LAYOUTS: LazyLock<LayoutSnapshot> = LazyLock::new(|| {
    serde_json::from_str(include_str!("pump_fun/instruction_layouts.json"))
        .expect("checked-in official IDL diagnostic snapshot must be valid")
});

pub fn instruction_layout(program: &Pubkey, data: &[u8]) -> Option<&'static InstructionLayout> {
    LAYOUTS
        .instructions
        .iter()
        .find(|layout| &layout.program == program && data.starts_with(&layout.discriminator))
}

#[derive(Default, Debug, Clone, Serialize)]
pub struct DecodeCounters {
    pub total: u64,
    pub observed_trade: u64,
    pub not_target_owner: u64,
    pub unsupported_program: u64,
    pub unsupported_instruction: u64,
    pub not_a_swap: u64,
    pub decode_error: u64,
}

impl DecodeCounters {
    pub fn record(&mut self, category: DecodeCategory) {
        self.total += 1;
        *match category {
            DecodeCategory::ObservedTrade => &mut self.observed_trade,
            DecodeCategory::NotTargetOwner => &mut self.not_target_owner,
            DecodeCategory::UnsupportedProgram => &mut self.unsupported_program,
            DecodeCategory::UnsupportedInstruction => &mut self.unsupported_instruction,
            DecodeCategory::NotASwap => &mut self.not_a_swap,
            DecodeCategory::DecodeError => &mut self.decode_error,
        } += 1;
    }
}

pub static DECODE_COUNTERS: LazyLock<Mutex<DecodeCounters>> =
    LazyLock::new(|| Mutex::new(DecodeCounters::default()));

pub fn log_summary() {
    let c = DECODE_COUNTERS
        .lock()
        .expect("decode counter lock poisoned");
    tracing::info!(
        total = c.total,
        OBSERVED_TRADE = c.observed_trade,
        NOT_TARGET_OWNER = c.not_target_owner,
        UNSUPPORTED_PROGRAM = c.unsupported_program,
        UNSUPPORTED_INSTRUCTION = c.unsupported_instruction,
        NOT_A_SWAP = c.not_a_swap,
        DECODE_ERROR = c.decode_error,
        "Cumulative Yellowstone decode summary (received events, including duplicates)"
    );
}
