use anyhow::Result;
use copy_trade::kernel::config::Config;
use copy_trade::kernel::logger::tracing::Tracing;
use copy_trade::modules::stream::geyser_stream::GeyserStream;
use dotenvy::dotenv;

#[tokio::main]
async fn main() -> Result<()> {
    dotenv().ok();

    Tracing::init();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "paper") {
        return copy_trade::paper_trading::runtime::cli(&args[1..]);
    }
    Config::init_configs()?;

    copy_trade::paper_trading::runtime::start(
        copy_trade::modules::stream::config::FOLLOW_WALLETS.clone(),
    )
    .await?;

    GeyserStream::transaction_target().await
}
