use crate::kernel::clients::rpc_helius::RpcHelius;
use anyhow::{Result, bail};
use solana_sdk::transaction::VersionedTransaction;

pub struct TransactionSender;

impl TransactionSender {
    pub async fn send_base64(_transaction: &VersionedTransaction) -> Result<String> {
        Self::real_submission_disabled()
    }

    fn real_submission_disabled<T>() -> Result<T> {
        bail!("Real transaction submission is disabled in this prototype")
    }

    pub async fn simulate_transaction(transaction: &VersionedTransaction) {
        match RpcHelius::get_rpc_client()
            .simulate_transaction(transaction)
            .await
        {
            Ok(response) => {
                let simulate = response.value;

                if simulate.err.is_none() {
                    tracing::info!("Simulate success");
                }

                if simulate.err.is_some() {
                    tracing::error!("Simulate error");
                    tracing::error!("{:#?}", simulate);
                }
            }

            Err(error) => {
                tracing::error!("Failed to simulate transaction: {:#?}", error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use solana_sdk::message::{Message, VersionedMessage};
    use solana_sdk::transaction::VersionedTransaction;

    #[tokio::test]
    async fn real_submission_is_disabled() {
        let transaction = VersionedTransaction {
            signatures: Vec::new(),
            message: VersionedMessage::Legacy(Message::default()),
        };

        assert!(
            super::TransactionSender::send_base64(&transaction)
                .await
                .is_err()
        );
    }
}
