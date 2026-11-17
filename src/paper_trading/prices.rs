use super::engine::{Price, Prices};
use anyhow::Result;
use rust_decimal::Decimal;
use serde_json::Value;
use std::{collections::BTreeMap, str::FromStr};

// Public unauthenticated read-only API. A retrieval time is not an exchange tick time.
pub async fn fetch(mints: &[String]) -> Result<Prices> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()?;
    let mut selected: BTreeMap<String, (Decimal, Price)> = BTreeMap::new();
    for chunk in mints.chunks(30) {
        let url = format!(
            "https://api.dexscreener.com/tokens/v1/solana/{}",
            chunk.join(",")
        );
        let text = client
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        let pairs: Vec<Value> = serde_json::from_str(&text)?;
        let fetched_at = chrono::Utc::now().timestamp();
        for pair in pairs {
            if pair["chainId"] != "solana" {
                continue;
            }
            let activity = pair["txns"]["m5"]["buys"].as_u64().unwrap_or(0)
                + pair["txns"]["m5"]["sells"].as_u64().unwrap_or(0);
            if activity == 0 {
                continue;
            }
            let Some(mint) = pair["baseToken"]["address"]
                .as_str()
                .filter(|m| mints.iter().any(|v| v == m))
            else {
                continue;
            };
            let Some(usd) = pair["priceUsd"]
                .as_str()
                .and_then(|s| Decimal::from_str(s).ok())
                .filter(|n| *n > Decimal::ZERO)
            else {
                continue;
            };
            let liquidity = pair["liquidity"]["usd"]
                .as_f64()
                .and_then(Decimal::from_f64_retain)
                .unwrap_or_default();
            if liquidity <= Decimal::ZERO {
                continue;
            }
            let source = format!(
                "{url}#pair={}",
                pair["pairAddress"].as_str().unwrap_or_default()
            );
            if selected.get(mint).is_none_or(|(old, _)| liquidity > *old) {
                selected.insert(
                    mint.to_string(),
                    (liquidity, Price { usd, fetched_at, source }),
                );
            }
        }
    }
    Ok(selected
        .into_iter()
        .map(|(mint, (_, price))| (mint, price))
        .collect())
}
