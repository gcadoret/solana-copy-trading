use anyhow::Result;
use copy_trade::kernel::config::Config;
use copy_trade::kernel::logger::tracing::Tracing;
use copy_trade::modules::stream::geyser_stream::GeyserStream;
use dotenvy::dotenv;

#[tokio::main]
async fn main() -> Result<()> {
    dotenv().ok();

    Tracing::init();
    Config::init_configs()?;

    GeyserStream::transaction_target().await
}
