mod common;
use copy_trade::paper_trading::{engine::*, store::Store};
use diesel::{connection::SimpleConnection, prelude::*};
use rust_decimal::Decimal as D;

#[test]
#[ignore = "requires PostgreSQL; creates and removes an isolated test schema"]
fn postgres_restart_atomicity_and_concurrent_idempotence() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL required");
    let mut admin = PgConnection::establish(&url).unwrap();
    let schema = format!(
        "paper_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    admin
        .batch_execute(&format!("CREATE SCHEMA {schema}"))
        .unwrap();
    let scoped = format!("{url}?options=-csearch_path%3D{schema}");
    let settings = Settings::default();
    let store = Store::connect(&scoped, &settings).unwrap();
    let raw = include_str!(
        "../diagnostics/activity-2026-11-16/transactions/2G7fjodseoAf6kkYJd9Cjxb1wB3P6fVoP68TMZe33D7Yc4E1fsZjCPpbR1fL9uPT9DgL5ujVucYYzTPm8mX5pdK6.json"
    );
    let tx = common::from_rpc(&serde_json::from_str(raw).unwrap()).unwrap();
    let wallet: solana_sdk::pubkey::Pubkey = "6DQAGJT7VZPVBsuG4kn3AvpyHCEi7B2RFFvMZdbqQqqP"
        .parse()
        .unwrap();
    let decoded = copy_trade::modules::decoder::transaction_decoder::TransactionDecoder::diagnose(
        &tx,
        &[wallet],
    );
    let event = copy_trade::paper_trading::runtime::source(decoded.trade.as_ref().unwrap(), 100);
    let token = event.mint.clone();
    let quote = event.quote_mint.clone();
    let joins: Vec<_> = (0..2)
        .map(|_| {
            let store = store.clone();
            let event = event.clone();
            std::thread::spawn(move || {
                store
                    .transact(|s| s.receive(event, &[wallet.to_string()]))
                    .unwrap()
            })
        })
        .collect();
    assert_eq!(
        joins
            .into_iter()
            .map(|j| usize::from(j.join().unwrap()))
            .sum::<usize>(),
        1
    );
    let prices: Prices = [
        (USDC, D::ONE),
        (SOL, D::from(100)),
        (token.as_str(), D::new(2, 5)),
        (quote.as_str(), D::from(7)),
    ]
    .into_iter()
    .map(|(mint, usd)| {
        (
            mint.into(),
            Price { usd, fetched_at: 102, source: "database test".into() },
        )
    })
    .collect();
    store
        .transact(|s| {
            s.settle(102, &prices);
            Ok(())
        })
        .unwrap();
    let cash = store.read().unwrap().cash;
    let result: anyhow::Result<()> = store.transact(|s| {
        s.cash = D::ZERO;
        anyhow::bail!("test rollback")
    });
    assert!(result.is_err());
    assert_eq!(store.read().unwrap().cash, cash);
    drop(store);
    let mut changed = settings;
    changed.initial = D::from(9000);
    let restored = Store::connect(&scoped, &changed).unwrap();
    assert_eq!(restored.read().unwrap().cash, cash);
    restored
        .transact(|s| {
            assert!(!s.receive(event, &[wallet.to_string()])?);
            s.settle(102, &prices);
            Ok(())
        })
        .unwrap();
    assert_eq!(restored.read().unwrap().movements.len(), 1);
    assert_eq!(restored.read().unwrap().settings.initial, D::from(1000));
    drop(restored);
    assert!(
        schema.starts_with("paper_test_")
            && schema
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
    );
    admin
        .batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
        .unwrap();
}
