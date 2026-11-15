use std::env;
use std::sync::LazyLock;

pub static GRPC_ENDPOINT: LazyLock<String> = LazyLock::new(|| {
    env::var("GRPC_ENDPOINT")
        .unwrap_or_else(|_| "https://solana-yellowstone-grpc.publicnode.com:443".to_string())
});

pub static GRPC_X_TOKEN: LazyLock<Option<String>> = LazyLock::new(|| {
    env::var("GRPC_X_TOKEN")
        .ok()
        .filter(|token| !token.trim().is_empty())
});

pub static OBSERVE_ONLY: LazyLock<bool> = LazyLock::new(|| {
    env::var("OBSERVE_ONLY")
        .unwrap_or_else(|_| "true".to_string())
        .parse::<bool>()
        .expect("OBSERVE_ONLY must be true or false")
});

pub static FOLLOW_WALLETS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let wallets = env::var("FOLLOW_WALLETS").expect("FOLLOW_WALLETS env not set");

    let wallets: Vec<String> = wallets
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();

    assert!(
        !wallets.is_empty(),
        "FOLLOW_WALLETS must contain at least one wallet"
    );
    wallets
});
