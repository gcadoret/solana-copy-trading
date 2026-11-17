use anyhow::{Result, ensure};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const USDC: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
pub const SOL: &str = "So11111111111111111111111111111111111111112";
const ONE: Decimal = Decimal::ONE;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub initial: Decimal,
    pub buy_amount: Decimal,
    pub max_positions: usize,
    pub slippage_percent: Decimal,
    pub delay_seconds: i64,
    pub fee_bps: Decimal,
    pub network_sol: Decimal,
    pub max_price_age_seconds: i64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            initial: Decimal::from(1000),
            buy_amount: Decimal::from(25),
            max_positions: 5,
            slippage_percent: ONE,
            delay_seconds: 2,
            fee_bps: Decimal::from(100),
            network_sol: Decimal::new(5, 6),
            max_price_age_seconds: 15,
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.initial.round_dp(6) == self.initial
                && self.buy_amount.round_dp(6) == self.buy_amount,
            "USDC settings support at most six decimal places"
        );
        ensure!(
            self.initial > Decimal::ZERO && self.buy_amount > Decimal::ZERO,
            "paper amounts must be positive"
        );
        ensure!(
            self.max_positions > 0 && self.delay_seconds >= 0 && self.max_price_age_seconds > 0,
            "invalid paper limits"
        );
        ensure!(
            self.slippage_percent >= Decimal::ZERO && self.slippage_percent < Decimal::from(100),
            "invalid slippage"
        );
        ensure!(
            self.fee_bps >= Decimal::ZERO
                && self.fee_bps < Decimal::from(10000)
                && self.network_sol >= Decimal::ZERO,
            "invalid fee model"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SourceTrade {
    pub signature: String,
    pub instruction: String,
    pub wallet: String,
    pub mint: String,
    pub token_decimals: u32,
    pub quote_mint: String,
    pub quote_decimals: u32,
    pub quantity: Decimal,
    pub quote_amount: Decimal,
    pub buy: bool,
    pub slot: u64,
    pub received_at: i64,
    #[serde(default)]
    pub reference: serde_json::Value,
}
impl SourceTrade {
    pub fn key(&self) -> String {
        format!("{}:{}:{}", self.signature, self.instruction, self.wallet)
    }
    pub fn position_key(&self) -> String {
        format!("{}:{}", self.wallet, self.mint)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Price {
    pub usd: Decimal,
    pub fetched_at: i64,
    pub source: String,
}
pub type Prices = BTreeMap<String, Price>;

fn price(prices: &Prices, mint: &str, now: i64, min_time: i64, age: i64) -> Option<Decimal> {
    let p = prices.get(mint)?;
    (p.usd > Decimal::ZERO
        && p.fetched_at >= min_time
        && p.fetched_at <= now
        && now - p.fetched_at <= age
        && !p.source.is_empty())
    .then_some(p.usd)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Position {
    pub wallet: String,
    pub mint: String,
    pub quantity: Decimal,
    pub cost: Decimal,
    pub realized: Decimal,
    pub buys: u64,
    pub sells: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Order {
    pub sequence: u64,
    pub reference_usdc: BTreeMap<String, Decimal>,
    pub processed_at: Option<i64>,
    pub source: SourceTrade,
    pub due_at: i64,
    pub status: String,
    pub sell_fraction: Option<Decimal>,
    pub filled_quantity: Decimal,
    pub notional_usdc: Decimal,
    pub fees_usdc: Decimal,
    pub realized_usdc: Decimal,
    pub execution_price_usdc: Option<Decimal>,
    pub prices: Prices,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Movement {
    pub key: String,
    pub cash_delta: Decimal,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub settings: Settings,
    pub cash: Decimal,
    pub positions: BTreeMap<String, Position>,
    pub orders: BTreeMap<String, Order>,
    pub movements: Vec<Movement>,
    // Only an explicit complete inventory baseline can turn unknown into known.
    pub inventories: BTreeMap<String, Option<Decimal>>,
    pub last_slots: BTreeMap<String, u64>,
    pub high_water: Decimal,
    pub max_drawdown: Decimal,
    pub gap_count: u64,
}
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct WalletSummary {
    pub realized_usdc: Decimal,
    pub priced_positions_usdc: Decimal,
    pub unrealized_priced_usdc: Decimal,
    pub unpriced_positions: usize,
    pub buys: u64,
    pub sells: u64,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Summary {
    pub cash_usdc: Decimal,
    pub priced_positions_usdc: Decimal,
    pub unpriced_positions: usize,
    pub priced_capital_usdc: Decimal,
    pub reliable: bool,
    pub realized_usdc: Decimal,
    pub unrealized_priced_usdc: Decimal,
    pub net_pnl_usdc: Option<Decimal>,
    pub buys: usize,
    pub sells: usize,
    pub ignored: BTreeMap<String, usize>,
    pub by_wallet: BTreeMap<String, WalletSummary>,
    pub max_drawdown: Option<Decimal>,
    pub closed_position_win_rate: Option<Decimal>,
    pub gap_count: u64,
}
impl State {
    pub fn new(settings: Settings) -> Result<Self> {
        settings.validate()?;
        Ok(Self {
            cash: settings.initial,
            high_water: settings.initial,
            settings,
            positions: BTreeMap::new(),
            orders: BTreeMap::new(),
            movements: Vec::new(),
            inventories: BTreeMap::new(),
            last_slots: BTreeMap::new(),
            max_drawdown: Decimal::ZERO,
            gap_count: 0,
        })
    }
    pub fn gap(&mut self) {
        self.gap_count += 1;
        for inventory in self.inventories.values_mut() {
            *inventory = None;
        }
    }
    pub fn seed(&mut self, wallet: &str, mint: &str, quantity: Decimal, slot: u64) -> Result<()> {
        ensure!(quantity >= Decimal::ZERO, "negative inventory");
        ensure!(
            !self.orders.values().any(|o| o.status == "PENDING"
                && o.source.wallet == wallet
                && o.source.mint == mint),
            "cannot replace inventory while orders for this wallet/mint are pending"
        );
        let key = format!("{wallet}:{mint}");
        ensure!(
            self.last_slots.get(&key).is_none_or(|last| slot >= *last),
            "inventory baseline older than processed trades"
        );
        self.last_slots.insert(key.clone(), slot);
        self.inventories.insert(key, Some(quantity));
        Ok(())
    }
    pub fn receive(&mut self, source: SourceTrade, followed: &[String]) -> Result<bool> {
        let key = source.key();
        if self.orders.contains_key(&key) {
            return Ok(false);
        }
        let pk = source.position_key();
        let mut status = "PENDING";
        let mut fraction = None;
        if source.quantity <= Decimal::ZERO
            || source.quote_amount <= Decimal::ZERO
            || source.token_decimals > 18
            || source.quote_decimals > 18
        {
            status = "SKIPPED_INVALID_SOURCE";
        } else if !followed.contains(&source.wallet) {
            status = "SKIPPED_NOT_TARGET_OWNER";
        } else if self
            .last_slots
            .get(&pk)
            .is_some_and(|slot| source.slot < *slot)
        {
            status = "SKIPPED_OUT_OF_ORDER";
            self.inventories.insert(pk.clone(), None);
        } else {
            let known = self.inventories.get(&pk).copied().flatten();
            if source.buy {
                self.inventories
                    .insert(pk.clone(), known.map(|n| n + source.quantity));
            } else if let Some(before) =
                known.filter(|n| *n >= source.quantity && *n > Decimal::ZERO)
            {
                fraction = Some(source.quantity / before);
                self.inventories
                    .insert(pk.clone(), Some(before - source.quantity));
            } else {
                self.inventories.insert(pk.clone(), None);
                status = "SKIPPED_UNKNOWN_INVENTORY";
            }
            self.last_slots.insert(pk, source.slot);
        }
        self.orders.insert(
            key,
            Order {
                sequence: self.orders.len() as u64 + 1,
                reference_usdc: BTreeMap::new(),
                processed_at: None,
                due_at: source.received_at + self.settings.delay_seconds,
                source,
                status: status.into(),
                sell_fraction: fraction,
                filled_quantity: Decimal::ZERO,
                notional_usdc: Decimal::ZERO,
                fees_usdc: Decimal::ZERO,
                realized_usdc: Decimal::ZERO,
                execution_price_usdc: None,
                prices: Prices::new(),
            },
        );
        Ok(true)
    }
    pub fn settle(&mut self, now: i64, prices: &Prices) {
        let mut due: Vec<_> = self
            .orders
            .iter()
            .filter(|(_, o)| o.status == "PENDING" && o.due_at <= now)
            .map(|(key, o)| (o.due_at, o.sequence, key.clone()))
            .collect();
        due.sort();
        for (_, _, key) in due {
            let mut order = self.orders[&key].clone();
            order.processed_at = Some(now);
            order.prices = prices.clone();
            order.status = self.fill(&mut order, now, prices).into();
            tracing::info!(key, status = order.status, quantity = %order.filled_quantity,
                notional_usdc = %order.notional_usdc, fees_usdc = %order.fees_usdc, "Paper order decision; virtual funds only");
            self.orders.insert(key, order);
        }
    }
    fn fill(&mut self, order: &mut Order, now: i64, prices: &Prices) -> &'static str {
        let age = self.settings.max_price_age_seconds;
        let get = |mint: &str| price(prices, mint, now, order.due_at, age);
        let (Some(token), Some(usdc), Some(sol), Some(quote)) = (
            get(&order.source.mint),
            get(USDC),
            get(SOL),
            get(&order.source.quote_mint),
        ) else {
            return "SKIPPED_UNPRICED";
        };
        order.reference_usdc.insert(
            "source_quote_amount".into(),
            order.source.quote_amount * quote / usdc,
        );
        if let Some(raw) = order.source.reference["network_fee_sol"]
            .as_str()
            .and_then(|s| s.parse::<Decimal>().ok())
        {
            order
                .reference_usdc
                .insert("source_network_fee".into(), raw * sol / usdc);
        }
        if let Some(fees) = order.source.reference["quote_fees"].as_object() {
            for (name, raw) in fees {
                if let Some(raw) = raw.as_str().and_then(|s| s.parse::<Decimal>().ok()) {
                    order
                        .reference_usdc
                        .insert(format!("source_{name}"), raw * quote / usdc);
                }
            }
        }
        let network = self.settings.network_sol * sol / usdc;
        let fee_rate = self.settings.fee_bps / Decimal::from(10000);
        let slip = self.settings.slippage_percent / Decimal::from(100);
        let execution = token / usdc
            * if order.source.buy {
                ONE + slip
            } else {
                ONE - slip
            };
        let pk = order.source.position_key();
        if order.source.buy {
            let open = self
                .positions
                .values()
                .filter(|p| p.quantity > Decimal::ZERO)
                .count();
            if self
                .positions
                .get(&pk)
                .is_none_or(|p| p.quantity <= Decimal::ZERO)
                && open >= self.settings.max_positions
            {
                return "SKIPPED_POSITION_LIMIT";
            }
            let notional = self.settings.buy_amount;
            let fees = (notional * fee_rate + network)
                .round_dp_with_strategy(6, RoundingStrategy::AwayFromZero);
            if self.cash < notional + fees {
                return "SKIPPED_INSUFFICIENT_BALANCE";
            }
            let quantity = (notional / execution)
                .round_dp_with_strategy(order.source.token_decimals, RoundingStrategy::ToZero);
            if quantity <= Decimal::ZERO {
                return "SKIPPED_DUST";
            }
            let position = self.positions.entry(pk).or_insert_with(|| Position {
                wallet: order.source.wallet.clone(),
                mint: order.source.mint.clone(),
                ..Default::default()
            });
            position.quantity += quantity;
            position.cost += notional + fees;
            position.buys += 1;
            self.cash -= notional + fees;
            order.filled_quantity = quantity;
            order.notional_usdc = notional;
            order.fees_usdc = fees;
            self.movements.push(Movement {
                key: order.source.key(),
                cash_delta: -notional - fees,
                reason: "BUY".into(),
            });
        } else {
            let Some(position) = self
                .positions
                .get_mut(&pk)
                .filter(|p| p.quantity > Decimal::ZERO)
            else {
                return "SKIPPED_NO_POSITION";
            };
            let Some(fraction) = order.sell_fraction else { return "SKIPPED_UNKNOWN_INVENTORY" };
            let quantity = (position.quantity * fraction)
                .round_dp_with_strategy(order.source.token_decimals, RoundingStrategy::ToZero);
            if quantity <= Decimal::ZERO {
                return "SKIPPED_DUST";
            }
            let notional =
                (quantity * execution).round_dp_with_strategy(6, RoundingStrategy::ToZero);
            let fees = (notional * fee_rate + network)
                .round_dp_with_strategy(6, RoundingStrategy::AwayFromZero);
            if self.cash + notional < fees {
                return "SKIPPED_INSUFFICIENT_BALANCE";
            }
            let cost = if quantity == position.quantity {
                position.cost
            } else {
                (position.cost * quantity / position.quantity)
                    .round_dp_with_strategy(6, RoundingStrategy::ToZero)
            };
            order.realized_usdc = notional - fees - cost;
            position.quantity -= quantity;
            position.cost -= cost;
            position.realized += order.realized_usdc;
            position.sells += 1;
            self.cash += notional - fees;
            order.filled_quantity = quantity;
            order.notional_usdc = notional;
            order.fees_usdc = fees;
            self.movements.push(Movement {
                key: order.source.key(),
                cash_delta: notional - fees,
                reason: "SELL".into(),
            });
        }
        order.execution_price_usdc = Some(execution);
        "FILLED"
    }
    pub fn summary(&mut self, now: i64, prices: &Prices) -> Summary {
        let mut value = Decimal::ZERO;
        let mut unrealized = Decimal::ZERO;
        let mut unpriced = 0;
        let mut by_wallet = BTreeMap::new();
        for p in self.positions.values() {
            let wallet = by_wallet
                .entry(p.wallet.clone())
                .or_insert_with(WalletSummary::default);
            wallet.realized_usdc += p.realized;
            wallet.buys += p.buys;
            wallet.sells += p.sells;
            if p.quantity == Decimal::ZERO {
                continue;
            }
            let get = |mint| price(prices, mint, now, 0, self.settings.max_price_age_seconds);
            if let (Some(token), Some(usdc)) = (get(&p.mint), get(USDC)) {
                let marked = p.quantity * token / usdc;
                value += marked;
                unrealized += marked - p.cost;
                wallet.priced_positions_usdc += marked;
                wallet.unrealized_priced_usdc += marked - p.cost;
            } else {
                unpriced += 1;
                wallet.unpriced_positions += 1;
            }
        }
        let reliable = unpriced == 0;
        let capital = self.cash + value;
        if reliable {
            self.high_water = self.high_water.max(capital);
            self.max_drawdown = self
                .max_drawdown
                .max((self.high_water - capital) / self.high_water);
        }
        let mut ignored = BTreeMap::new();
        for order in self
            .orders
            .values()
            .filter(|o| o.status.starts_with("SKIPPED"))
        {
            *ignored.entry(order.status.clone()).or_insert(0) += 1;
        }
        let closed: Vec<_> = self
            .positions
            .values()
            .filter(|p| p.quantity == Decimal::ZERO && p.sells > 0)
            .collect();
        let win_rate = if closed.is_empty() {
            None
        } else {
            Some(
                Decimal::from(closed.iter().filter(|p| p.realized > Decimal::ZERO).count() as u64)
                    / Decimal::from(closed.len() as u64),
            )
        };
        Summary {
            cash_usdc: self.cash,
            priced_positions_usdc: value,
            unpriced_positions: unpriced,
            priced_capital_usdc: capital,
            reliable,
            realized_usdc: self.positions.values().map(|p| p.realized).sum(),
            unrealized_priced_usdc: unrealized,
            net_pnl_usdc: reliable.then_some(capital - self.settings.initial),
            buys: self
                .orders
                .values()
                .filter(|o| o.status == "FILLED" && o.source.buy)
                .count(),
            sells: self
                .orders
                .values()
                .filter(|o| o.status == "FILLED" && !o.source.buy)
                .count(),
            ignored,
            by_wallet,
            max_drawdown: reliable.then_some(self.max_drawdown),
            closed_position_win_rate: win_rate,
            gap_count: self.gap_count,
        }
    }
}
