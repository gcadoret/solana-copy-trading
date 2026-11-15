use crate::modules::decoder::config::FILTER_WALLETS;
use crate::modules::stream::config::{FOLLOW_WALLETS, GRPC_ENDPOINT, OBSERVE_ONLY};
use anyhow::Context;
use solana_sdk::pubkey::Pubkey;
use std::str::FromStr;
use std::sync::LazyLock;

pub struct Config;

impl Config {
    pub fn init_configs() -> anyhow::Result<()> {
        Self::validate_observe_only(*OBSERVE_ONLY)?;

        let _ = &*GRPC_ENDPOINT;
        let _ = &*FOLLOW_WALLETS;
        for wallet in FOLLOW_WALLETS.iter() {
            Pubkey::from_str(wallet)
                .with_context(|| format!("Invalid public key in FOLLOW_WALLETS: {wallet}"))?;
        }
        let _ = &*FILTER_WALLETS;

        tracing::info!(
            "Observation-only configuration initialized for {} wallet(s)",
            FOLLOW_WALLETS.len()
        );
        Ok(())
    }

    fn validate_observe_only(observe_only: bool) -> anyhow::Result<()> {
        anyhow::ensure!(
            observe_only,
            "This prototype only supports OBSERVE_ONLY=true; transaction execution is disabled"
        );
        Ok(())
    }
}

pub static DATABASE_URL: LazyLock<String> =
    LazyLock::new(|| std::env::var("DATABASE_URL").expect("DATABASE_URL env not set"));

#[cfg(test)]
mod tests {
    #[test]
    fn observation_configuration_is_mandatory_for_this_prototype() {
        assert!(super::Config::validate_observe_only(true).is_ok());
        assert!(super::Config::validate_observe_only(false).is_err());
    }
}
