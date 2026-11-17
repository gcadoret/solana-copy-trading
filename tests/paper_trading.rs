use copy_trade::paper_trading::engine::*;
use rust_decimal::Decimal as D;

fn source(id: &str, buy: bool, quantity: i64) -> SourceTrade {
    SourceTrade {
        signature: id.into(),
        instruction: "outer:0".into(),
        wallet: "trader".into(),
        mint: "token".into(),
        token_decimals: 6,
        quote_mint: "non-sol-quote".into(),
        quote_decimals: 8,
        quantity: D::from(quantity),
        quote_amount: D::from(999),
        buy,
        slot: id.parse().unwrap_or(100),
        received_at: 100,
        reference: serde_json::Value::Null,
    }
}
fn prices(at: i64) -> Prices {
    [(USDC, D::ONE), (SOL, D::from(100)), ("token", D::from(2)), ("non-sol-quote", D::from(7))]
        .into_iter()
        .map(|(mint, usd)| {
            (
                mint.into(),
                Price {
                    usd,
                    fetched_at: at,
                    source: "deterministic test fixture; not a historical market price".into(),
                },
            )
        })
        .collect()
}
fn receive(state: &mut State, trade: SourceTrade) {
    state.receive(trade, &["trader".into()]).unwrap();
}
fn engine() -> State {
    State::new(Settings::default()).unwrap()
}

#[test]
fn buy_uses_delayed_price_slippage_fees_and_non_sol_quote_without_copying_reference_price() {
    let mut s = engine();
    receive(&mut s, source("1", true, 100));
    s.settle(101, &prices(101));
    assert_eq!(s.cash, D::from(1000));
    s.settle(102, &prices(102));
    let order = &s.orders["1:outer:0:trader"];
    assert_eq!(order.status, "FILLED");
    assert_eq!(order.execution_price_usdc, Some(D::new(202, 2)));
    assert_eq!(order.fees_usdc, D::new(2505, 4));
    assert_eq!(s.cash, D::new(9747495, 4));
    assert_eq!(
        order.filled_quantity,
        (D::from(25) / D::new(202, 2))
            .round_dp_with_strategy(6, rust_decimal::RoundingStrategy::ToZero)
    );
}
#[test]
fn partial_then_full_sell_allocates_cost_and_realizes_only_sold_quantity() {
    let mut s = engine();
    s.seed("trader", "token", D::ZERO, 0).unwrap();
    receive(&mut s, source("1", true, 100));
    s.settle(102, &prices(102));
    let original = s.positions["trader:token"].quantity;
    receive(&mut s, source("2", false, 25));
    s.settle(102, &prices(102));
    assert_eq!(
        s.positions["trader:token"].quantity,
        original - s.orders["2:outer:0:trader"].filled_quantity
    );
    assert_eq!(
        s.orders["2:outer:0:trader"].sell_fraction,
        Some(D::new(25, 2))
    );
    receive(&mut s, source("3", false, 75));
    s.settle(102, &prices(102));
    assert_eq!(s.positions["trader:token"].quantity, D::ZERO);
    assert_eq!(s.positions["trader:token"].cost, D::ZERO);
    assert_eq!(s.cash - D::from(1000), s.positions["trader:token"].realized);
}
#[test]
fn additions_do_not_consume_another_position_slot() {
    let mut s = engine();
    s.settings.max_positions = 1;
    receive(&mut s, source("1", true, 100));
    receive(&mut s, source("2", true, 100));
    let mut other = source("3", true, 100);
    other.mint = "other".into();
    receive(&mut s, other);
    let mut p = prices(102);
    p.insert("other".into(), p["token"].clone());
    s.settle(102, &p);
    assert_eq!(s.positions.len(), 1);
    assert_eq!(s.positions["trader:token"].buys, 2);
    assert_eq!(
        s.orders["3:outer:0:trader"].status,
        "SKIPPED_POSITION_LIMIT"
    );
}
#[test]
fn insufficient_balance_and_missing_position_are_explicit() {
    let mut s = engine();
    s.cash = D::from(25);
    receive(&mut s, source("1", true, 100));
    s.settle(102, &prices(102));
    assert_eq!(
        s.orders["1:outer:0:trader"].status,
        "SKIPPED_INSUFFICIENT_BALANCE"
    );
    s.seed("trader", "token", D::from(100), 1).unwrap();
    receive(&mut s, source("2", false, 100));
    s.settle(102, &prices(102));
    assert_eq!(s.orders["2:outer:0:trader"].status, "SKIPPED_NO_POSITION");
}
#[test]
fn missing_stale_or_pre_delay_prices_never_create_a_fill() {
    for p in [Prices::new(), prices(101), prices(102)] {
        let mut s = engine();
        receive(&mut s, source("1", true, 100));
        s.settle(130, &p);
        assert_eq!(s.orders["1:outer:0:trader"].status, "SKIPPED_UNPRICED");
        assert!(s.positions.is_empty());
    }
}
#[test]
fn restart_idempotence_and_disconnect_preserve_cash_but_invalidate_inventory() {
    let mut s = engine();
    s.seed("trader", "token", D::ZERO, 0).unwrap();
    receive(&mut s, source("1", true, 100));
    let mut restored: State = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    restored.settle(102, &prices(102));
    let cash = restored.cash;
    assert!(
        !restored
            .receive(source("1", true, 100), &["trader".into()])
            .unwrap()
    );
    restored.settle(103, &prices(103));
    assert_eq!(restored.cash, cash);
    restored.gap();
    receive(&mut restored, source("2", false, 100));
    assert_eq!(
        restored.orders["2:outer:0:trader"].status,
        "SKIPPED_UNKNOWN_INVENTORY"
    );
    assert_eq!(restored.cash, cash);
}
#[test]
fn instruction_and_wallet_are_part_of_idempotence_key() {
    let mut s = engine();
    let mut t = source("1", true, 100);
    receive(&mut s, t.clone());
    t.instruction = "inner:0:1".into();
    receive(&mut s, t);
    assert_eq!(s.orders.len(), 2);
}
#[test]
fn summary_marks_unpriced_capital_unreliable_and_does_not_realize_open_gains() {
    let mut s = engine();
    receive(&mut s, source("1", true, 100));
    s.settle(102, &prices(102));
    let report = s.summary(102, &Prices::new());
    assert!(!report.reliable);
    assert_eq!(report.unpriced_positions, 1);
    assert_eq!(report.realized_usdc, D::ZERO);
    assert!(report.net_pnl_usdc.is_none());
    assert!(s.summary(102, &prices(102)).reliable);
}
#[test]
fn ownership_out_of_order_and_unknown_inventory_do_not_fabricate_trades() {
    let mut s = engine();
    s.receive(source("1", true, 100), &["other".into()])
        .unwrap();
    assert_eq!(
        s.orders["1:outer:0:trader"].status,
        "SKIPPED_NOT_TARGET_OWNER"
    );
    receive(&mut s, source("3", true, 100));
    receive(&mut s, source("2", false, 50));
    assert_eq!(s.orders["2:outer:0:trader"].status, "SKIPPED_OUT_OF_ORDER");
}

#[test]
fn usdc_is_not_assumed_to_be_one_dollar_and_quote_conversion_requires_its_price() {
    let mut s = engine();
    receive(&mut s, source("1", true, 100));
    let mut p = prices(102);
    p.get_mut(USDC).unwrap().usd = D::new(5, 1);
    s.settle(102, &p);
    assert_eq!(
        s.orders["1:outer:0:trader"].execution_price_usdc,
        Some(D::new(404, 2))
    );
    let mut s = engine();
    receive(&mut s, source("1", true, 100));
    p.remove("non-sol-quote");
    s.settle(102, &p);
    assert_eq!(s.orders["1:outer:0:trader"].status, "SKIPPED_UNPRICED");
}

#[test]
fn paper_modules_have_no_signer_or_transaction_submission_dependency() {
    for source in [
        include_str!("../src/paper_trading/engine.rs"),
        include_str!("../src/paper_trading/store.rs"),
        include_str!("../src/paper_trading/runtime.rs"),
        include_str!("../src/paper_trading/prices.rs"),
    ] {
        for forbidden in [
            "SignerKeypair",
            "sendTransaction",
            "send_transaction",
            "simulate_transaction",
            "WALLET_PRIVATE_KEY",
        ] {
            assert!(
                !source.contains(forbidden),
                "unexpected capability: {forbidden}"
            );
        }
    }
}
