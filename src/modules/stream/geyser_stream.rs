use crate::kernel::cache::block_hash_cache::BlockHashCache;
use crate::kernel::wallet::signer::SignerKeypair;
use crate::modules::decoder::config::FILTER_WALLETS;
use crate::modules::decoder::diagnostics::{DECODE_COUNTERS, log_summary};
use crate::modules::decoder::pump_fun::config::PUMP_FUN_PROGRAM_ID_PUBKEY;
use crate::modules::decoder::transaction_decoder::TransactionDecoder;
use crate::modules::stream::config::{FOLLOW_WALLETS, GRPC_ENDPOINT, GRPC_X_TOKEN};
use anyhow::Result;
use futures::{SinkExt, StreamExt};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::time::sleep;
use yellowstone_grpc_client::{
    ClientTlsConfig, GeyserGrpcBuilderResult, GeyserGrpcClient, Interceptor,
};
use yellowstone_grpc_proto::geyser::subscribe_update::UpdateOneof;
use yellowstone_grpc_proto::geyser::{
    CommitmentLevel, SubscribeRequest, SubscribeRequestFilterBlocksMeta,
    SubscribeRequestFilterTransactions,
};

pub struct GeyserStream;

struct AbortOnDrop(tokio::task::JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

const RETRY_BASE_MS: u64 = 1_000;
const RETRY_MAX_MS: u64 = 60_000;
const STABLE_CONNECTION: Duration = Duration::from_secs(300);
const MAX_RECENT_SIGNATURES: usize = 10_000;

static RECENT_SIGNATURES: LazyLock<Mutex<RecentSignatures>> =
    LazyLock::new(|| Mutex::new(RecentSignatures::new(MAX_RECENT_SIGNATURES)));

struct RecentSignatures {
    capacity: usize,
    order: VecDeque<Vec<u8>>,
    signatures: HashSet<Vec<u8>>,
}

impl RecentSignatures {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            order: VecDeque::with_capacity(capacity),
            signatures: HashSet::with_capacity(capacity),
        }
    }

    fn insert(&mut self, signature: &[u8]) -> bool {
        if self.signatures.contains(signature) {
            return false;
        }

        let signature = signature.to_vec();
        self.signatures.insert(signature.clone());
        self.order.push_back(signature);

        if self.order.len() > self.capacity
            && let Some(expired) = self.order.pop_front()
        {
            self.signatures.remove(&expired);
        }

        true
    }
}

fn retry_ceiling_ms(attempt: u32) -> u64 {
    RETRY_BASE_MS
        .saturating_mul(1_u64 << attempt.min(16))
        .min(RETRY_MAX_MS)
}

fn retry_delay_with_jitter(attempt: u32, jitter_ms: u64) -> Duration {
    let ceiling_ms = retry_ceiling_ms(attempt);
    let minimum_ms = ceiling_ms / 2;
    Duration::from_millis(minimum_ms + jitter_ms.min(ceiling_ms - minimum_ms))
}

fn retry_delay(attempt: u32) -> Duration {
    let ceiling_ms = retry_ceiling_ms(attempt);
    let jitter_range_ms = ceiling_ms - ceiling_ms / 2 + 1;
    retry_delay_with_jitter(attempt, rand::random::<u64>() % jitter_range_ms)
}

impl GeyserStream {
    pub async fn transaction_self() -> Result<()> {
        loop {
            sleep(Duration::from_secs(5)).await;

            tracing::info!("Stream transaction SELF started");

            let filter = HashMap::from([
                (
                    "failed".into(),
                    SubscribeRequestFilterTransactions {
                        vote: Some(false),
                        failed: Some(true),
                        account_required: vec![SignerKeypair::pubkey().to_string()],
                        ..Default::default()
                    },
                ),
                (
                    "success".into(),
                    SubscribeRequestFilterTransactions {
                        vote: Some(false),
                        failed: Some(false),
                        account_required: vec![SignerKeypair::pubkey().to_string()],
                        ..Default::default()
                    },
                ),
            ]);

            match Self::transaction(filter, CommitmentLevel::Processed, "SELF").await {
                Ok(()) => {
                    tracing::warn!("Transaction SELF stream closed, reconnecting...");
                }
                Err(error) => {
                    tracing::error!(error =? error, "Transaction SELF stream closed, reconnecting...");
                }
            }
        }
    }

    pub async fn transaction_target() -> Result<()> {
        // Independent of traffic and reconnections, cumulative since process start.
        let summary_task = tokio::spawn(async {
            let period = Duration::from_secs(60);
            let mut interval =
                tokio::time::interval_at(tokio::time::Instant::now() + period, period);
            loop {
                interval.tick().await;
                log_summary();
            }
        });
        let _summary_guard = AbortOnDrop(summary_task);
        let filter = HashMap::from([(
            "filter".into(),
            SubscribeRequestFilterTransactions {
                vote: Some(false),
                failed: Some(false),
                account_include: FOLLOW_WALLETS.clone(),
                account_required: vec![PUMP_FUN_PROGRAM_ID_PUBKEY.to_string()],
                ..Default::default()
            },
        )]);

        let mut retry_attempt = 0_u32;

        loop {
            let connection_started = Instant::now();
            tracing::info!("Connecting Yellowstone TARGET subscription");

            let result =
                Self::transaction(filter.clone(), CommitmentLevel::Processed, "TARGET").await;
            crate::paper_trading::runtime::gap().await;
            let connection_duration = connection_started.elapsed();
            let error = match result {
                Ok(()) => "Yellowstone subscription ended".to_string(),
                Err(error) => error.to_string(),
            };

            if connection_duration >= STABLE_CONNECTION {
                retry_attempt = 0;
            }

            let delay = retry_delay(retry_attempt);
            let reconnect_attempt = retry_attempt.saturating_add(1);
            tracing::warn!(
                attempt = reconnect_attempt,
                delay_ms = delay.as_millis() as u64,
                connection_duration_ms = connection_duration.as_millis() as u64,
                error,
                "Yellowstone TARGET disconnected; reconnecting"
            );
            retry_attempt = reconnect_attempt;
            sleep(delay).await;
        }
    }

    async fn transaction(
        filter: HashMap<String, SubscribeRequestFilterTransactions>,
        commitment: CommitmentLevel,
        subscription_name: &'static str,
    ) -> Result<()> {
        let mut client = Self::init_client().await?;
        let (mut subscribe, mut stream) = client.subscribe().await?;

        subscribe
            .send(SubscribeRequest {
                slots: HashMap::new(),
                accounts: HashMap::new(),
                transactions: filter,
                transactions_status: HashMap::new(),
                entry: HashMap::new(),
                blocks: HashMap::new(),
                blocks_meta: HashMap::new(),
                commitment: Some(commitment as i32),
                accounts_data_slice: vec![],
                ping: None,
                from_slot: None,
            })
            .await?;

        tracing::info!(
            subscription = subscription_name,
            "Yellowstone subscription established"
        );

        let mut events_received = 0_u64;
        loop {
            let message = match stream.next().await {
                Some(Ok(message)) => message,
                Some(Err(error)) => return Err(error.into()),
                None => anyhow::bail!("Yellowstone {subscription_name} stream ended"),
            };

            let Some(UpdateOneof::Transaction(transaction)) = message.update_oneof else {
                continue;
            };
            events_received += 1;

            let transaction_info = transaction.transaction.as_ref();
            tracing::info!(
                subscription = subscription_name,
                event_count = events_received,
                slot = transaction.slot,
                signature = transaction_info
                    .map(|info| bs58::encode(&info.signature).into_string())
                    .unwrap_or_default(),
                "Received Yellowstone transaction event"
            );

            let wallets: Vec<_> = FILTER_WALLETS.iter().map(|w| *w.key()).collect();
            let report = TransactionDecoder::diagnose(&transaction, &wallets);
            report.log(
                &transaction_info
                    .map(|info| bs58::encode(&info.signature).into_string())
                    .unwrap_or_default(),
                transaction.slot,
            );
            DECODE_COUNTERS
                .lock()
                .expect("decode counter lock poisoned")
                .record(report.category);
            if report.details.iter().any(|detail| {
                use crate::modules::decoder::diagnostics::DecodeCategory;
                detail.category == DecodeCategory::DecodeError
                    || (matches!(
                        detail.category,
                        DecodeCategory::UnsupportedInstruction | DecodeCategory::UnsupportedProgram
                    ) && detail
                        .actual_user
                        .is_some_and(|user| wallets.contains(&user)))
            }) {
                crate::paper_trading::runtime::gap().await;
            }
            for trade in &report.trades {
                crate::paper_trading::runtime::submit(trade).await?;
            }
            let parsed_transactions = report.trades;

            if !parsed_transactions.is_empty() {
                let is_new = RECENT_SIGNATURES
                    .lock()
                    .expect("recent transaction signature lock poisoned")
                    .insert(&parsed_transactions[0].signature);
                if !is_new {
                    tracing::debug!(
                        signature = %bs58::encode(&parsed_transactions[0].signature).into_string(),
                        "Ignoring duplicate Yellowstone transaction"
                    );
                    continue;
                }

                for parsed_transaction in parsed_transactions {
                    tracing::info!(
                        action = ?parsed_transaction.instruction.action,
                        wallet = %parsed_transaction.instruction.wallet,
                        mint = %parsed_transaction.instruction.mint,
                        quote_mint = %parsed_transaction.instruction.quote_mint,
                        quote_decimals = parsed_transaction.instruction.quote_decimals,
                        quote_amount = %parsed_transaction.instruction.quote_amount,
                        protocol_fee = %parsed_transaction.instruction.quote_fees.protocol,
                        creator_fee = %parsed_transaction.instruction.quote_fees.creator,
                        buyback_fee = %parsed_transaction.instruction.quote_fees.buyback,
                        holder_rewards = %parsed_transaction.instruction.quote_fees.holder_rewards,
                        cashback = %parsed_transaction.instruction.quote_fees.cashback,
                        token_amount = %parsed_transaction.instruction.token_amount,
                        price = %parsed_transaction.instruction.price,
                        network_fee_sol = %parsed_transaction.tx_fee,
                        status = ?parsed_transaction.status,
                        slot = parsed_transaction.slot,
                        signature = %bs58::encode(&parsed_transaction.signature).into_string(),
                        "Observed target trade; execution is disabled"
                    );
                }
            }
        }
    }

    pub async fn blocks_meta() -> Result<()> {
        loop {
            tracing::info!("Stream block meta started");

            let mut client = Self::init_client().await?;
            let (mut subscribe, mut stream) = client.subscribe().await?;

            let block_meta_filters =
                HashMap::from([("all_blocks".into(), SubscribeRequestFilterBlocksMeta {})]);

            subscribe
                .send(SubscribeRequest {
                    slots: HashMap::new(),
                    accounts: HashMap::new(),
                    transactions: HashMap::new(),
                    transactions_status: HashMap::new(),
                    entry: HashMap::new(),
                    blocks: HashMap::new(),
                    blocks_meta: block_meta_filters,
                    commitment: Some(CommitmentLevel::Finalized as i32),
                    accounts_data_slice: vec![],
                    ping: None,
                    from_slot: None,
                })
                .await?;

            while let Some(message) = stream.next().await {
                match message {
                    Ok(msg) => {
                        if let Some(UpdateOneof::BlockMeta(block)) = msg.update_oneof {
                            BlockHashCache::set(&block.blockhash);
                        }
                    }
                    Err(error) => {
                        tracing::error!(error = ?error, "Block meta stream");
                        break;
                    }
                }
            }

            tracing::warn!("Blick meta stream closed, reconnecting...");
        }
    }

    async fn init_client() -> GeyserGrpcBuilderResult<GeyserGrpcClient<impl Interceptor>> {
        GeyserGrpcClient::build_from_shared(GRPC_ENDPOINT.clone())?
            .x_token(GRPC_X_TOKEN.clone())?
            .tls_config(ClientTlsConfig::new().with_native_roots())?
            .tcp_keepalive(Some(Duration::from_secs(30)))
            .http2_keep_alive_interval(Duration::from_secs(300))
            .keep_alive_while_idle(false)
            .keep_alive_timeout(Duration::from_secs(20))
            .connect()
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::{RecentSignatures, retry_ceiling_ms, retry_delay_with_jitter};
    use std::time::Duration;

    #[test]
    fn reconnect_delay_exponentially_grows_and_caps() {
        assert_eq!(retry_ceiling_ms(0), 1_000);
        assert_eq!(retry_ceiling_ms(1), 2_000);
        assert_eq!(retry_ceiling_ms(10), 60_000);
        assert_eq!(retry_ceiling_ms(u32::MAX), 60_000);

        assert_eq!(retry_delay_with_jitter(0, 0), Duration::from_millis(500));
        assert_eq!(retry_delay_with_jitter(0, u64::MAX), Duration::from_secs(1));
        assert_eq!(
            retry_delay_with_jitter(u32::MAX, u64::MAX),
            Duration::from_secs(60)
        );
    }

    #[test]
    fn recently_seen_signatures_are_deduplicated_with_a_fixed_capacity() {
        let mut recent = RecentSignatures::new(2);

        assert!(recent.insert(&[1]));
        assert!(recent.insert(&[2]));
        assert!(!recent.insert(&[1]));
        assert!(recent.insert(&[3]));
        assert_eq!(recent.order.len(), 2);
        assert_eq!(recent.signatures.len(), 2);
        assert!(recent.insert(&[1]));
    }
}
