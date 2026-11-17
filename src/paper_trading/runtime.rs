use super::{
    engine::{Prices, SOL, Settings, SourceTrade, USDC},
    prices,
    store::Store,
};
use crate::{
    entities::trade::types::{TradeAction, TradeStatus},
    modules::decoder::types::ParsedTransaction,
};
use anyhow::{Context, Result, ensure};
use rust_decimal::Decimal;
use std::{collections::BTreeSet, str::FromStr, sync::OnceLock, time::Duration};

static SERVICE: OnceLock<(Store, Vec<String>)> = OnceLock::new();
pub fn settings() -> Result<Settings> {
    fn env<T: FromStr>(name: &str, fallback: T) -> Result<T>
    where
        T::Err: std::fmt::Display,
    {
        match std::env::var(name) {
            Ok(v) => v.parse().map_err(|e| anyhow::anyhow!("{name}: {e}")),
            Err(_) => Ok(fallback),
        }
    }
    let d = Settings::default();
    let s = Settings {
        initial: env("PAPER_INITIAL_BALANCE_USDC", d.initial)?,
        buy_amount: env("PAPER_BUY_AMOUNT_USDC", d.buy_amount)?,
        max_positions: env("PAPER_MAX_OPEN_POSITIONS", d.max_positions)?,
        slippage_percent: env("PAPER_SLIPPAGE_PERCENT", d.slippage_percent)?,
        delay_seconds: env("PAPER_EXECUTION_DELAY_SECONDS", d.delay_seconds)?,
        fee_bps: env("PAPER_ESTIMATED_FEE_BPS", d.fee_bps)?,
        network_sol: env("PAPER_NETWORK_FEE_SOL", d.network_sol)?,
        max_price_age_seconds: env("PAPER_MAX_PRICE_AGE_SECONDS", d.max_price_age_seconds)?,
    };
    s.validate()?;
    Ok(s)
}
pub fn connect() -> Result<Store> {
    ensure!(
        std::env::var("OBSERVE_ONLY").as_deref() == Ok("true"),
        "paper trading requires OBSERVE_ONLY=true"
    );
    Store::connect(
        &std::env::var("PAPER_DATABASE_URL")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .context("PAPER_DATABASE_URL or DATABASE_URL required for paper trading")?,
        &settings()?,
    )
}
pub fn source(tx: &ParsedTransaction, received_at: i64) -> SourceTrade {
    let ix = &tx.instruction;
    SourceTrade {
        signature: bs58::encode(&tx.signature).into_string(),
        instruction: tx.instruction_path.clone(),
        wallet: ix.wallet.to_string(),
        mint: ix.mint.to_string(),
        token_decimals: ix.token_decimals,
        quote_mint: ix.quote_mint.to_string(),
        quote_decimals: ix.quote_decimals,
        quantity: ix.token_amount,
        quote_amount: ix.quote_amount,
        buy: ix.action == TradeAction::Buy,
        slot: tx.slot as u64,
        received_at,
        reference: serde_json::json!({"program": ix.program_id.to_string(),
            "network_fee_sol": tx.tx_fee.to_string(), "quote_fees": {
                "protocol":ix.quote_fees.protocol.to_string(), "creator":ix.quote_fees.creator.to_string(),
                "buyback":ix.quote_fees.buyback.to_string(), "holder_rewards":ix.quote_fees.holder_rewards.to_string(),
                "cashback":ix.quote_fees.cashback.to_string()}, "fee_currency":ix.quote_mint.to_string()}),
    }
}
pub async fn submit(tx: &ParsedTransaction) -> Result<()> {
    let Some((store, wallets)) = SERVICE.get() else { return Ok(()) };
    if tx.status != TradeStatus::Success {
        return Ok(());
    }
    let event = source(tx, chrono::Utc::now().timestamp());
    loop {
        let store = store.clone();
        let wallets = wallets.clone();
        let event = event.clone();
        let result =
            tokio::task::spawn_blocking(move || store.transact(|s| s.receive(event, &wallets)))
                .await?;
        match result {
            Ok(_) => return Ok(()),
            Err(error) => {
                tracing::error!(%error, "Paper source persistence failed; ingestion paused for retry");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}
pub async fn gap() {
    let Some((store, _)) = SERVICE.get() else { return };
    loop {
        let store = store.clone();
        let result = tokio::task::spawn_blocking(move || {
            store.transact(|s| {
                s.gap();
                Ok(())
            })
        })
        .await;
        match result {
            Ok(Ok(())) => return,
            error => {
                tracing::error!(
                    ?error,
                    "Paper inventory gap persistence failed; retrying before ingestion resumes"
                );
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}
pub async fn start(wallets: Vec<String>) -> Result<()> {
    let enabled = std::env::var("PAPER_TRADING_ENABLED").unwrap_or_else(|_| "false".into());
    ensure!(
        enabled == "true" || enabled == "false",
        "invalid PAPER_TRADING_ENABLED"
    );
    if enabled == "false" {
        return Ok(());
    }
    let store = connect()?;
    store.register_wallets(&wallets)?;
    store.transact(|s| {
        s.gap();
        Ok(())
    })?;
    SERVICE
        .set((store.clone(), wallets))
        .map_err(|_| anyhow::anyhow!("paper service already initialized"))?;
    tracing::info!(settings = ?store.read()?.settings, "Paper trading enabled; virtual funds only");
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_summary = 0;
        loop {
            interval.tick().await;
            if let Err(error) = tick(&store, &mut last_summary).await {
                tracing::error!(%error, "Paper worker error; state retained for retry");
            }
        }
    });
    Ok(())
}
async fn tick(store: &Store, last_summary: &mut i64) -> Result<()> {
    let snapshot = store.read()?;
    let now = chrono::Utc::now().timestamp();
    let due: Vec<_> = snapshot
        .orders
        .values()
        .filter(|o| o.status == "PENDING" && o.due_at <= now)
        .collect();
    let summary_due = now - *last_summary >= 60;
    if due.is_empty() && !summary_due {
        return Ok(());
    }
    let mut mints: BTreeSet<_> = [USDC.to_string(), SOL.to_string()].into_iter().collect();
    for order in due {
        mints.insert(order.source.mint.clone());
        mints.insert(order.source.quote_mint.clone());
    }
    for position in snapshot
        .positions
        .values()
        .filter(|p| p.quantity > Decimal::ZERO)
    {
        mints.insert(position.mint.clone());
    }
    let prices = match prices::fetch(&mints.into_iter().collect::<Vec<_>>()).await {
        Ok(prices) => prices,
        Err(error) => {
            tracing::warn!(%error, "Paper prices unavailable; due orders will be skipped explicitly");
            Prices::new()
        }
    };
    let now = chrono::Utc::now().timestamp();
    let summary = store.transact(|s| {
        s.settle(now, &prices);
        Ok(s.summary(now, &prices))
    })?;
    if summary_due {
        store.valuation(&serde_json::json!({"summary":summary,"prices":prices}))?;
        tracing::info!(summary = %serde_json::to_string(&summary)?, "Paper portfolio summary; indicative valuation");
        *last_summary = now;
    }
    Ok(())
}
pub fn cli(args: &[String]) -> Result<()> {
    let store = connect()?;
    match args.first().map(String::as_str) {
        Some("wallet") => println!(
            "{}",
            serde_json::to_string_pretty(
                &serde_json::json!({"state":store.read()?,"last_recorded_valuation":store.latest_valuation()?})
            )?
        ),
        Some("operations") => {
            let state = store.read()?;
            let mut orders: Vec<_> = state.orders.values().collect();
            orders.sort_by_key(|o| std::cmp::Reverse((o.source.received_at, o.source.slot)));
            println!(
                "{}",
                serde_json::to_string_pretty(&orders.into_iter().take(50).collect::<Vec<_>>())?
            );
        }
        Some("seed-inventory") => {
            ensure!(
                args.len() == 7,
                "usage: paper seed-inventory WALLET MINT QUANTITY SLOT PROVENANCE complete"
            );
            ensure!(
                args[6] == "complete" && !args[5].is_empty(),
                "explicit complete-inventory provenance required"
            );
            let wallet = args[1].parse::<solana_sdk::pubkey::Pubkey>()?.to_string();
            let mint = args[2].parse::<solana_sdk::pubkey::Pubkey>()?.to_string();
            let quantity: Decimal = args[3].parse()?;
            let slot = args[4].parse()?;
            store.baseline(&serde_json::json!({"wallet":wallet,"mint":mint,"quantity":quantity.to_string(),"slot":slot,"provenance":args[5]}))?;
            store.transact(|s| s.seed(&wallet, &mint, quantity, slot))?;
        }
        _ => anyhow::bail!("paper commands: wallet | operations | seed-inventory"),
    }
    Ok(())
}
