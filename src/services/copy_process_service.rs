use crate::modules::decoder::types::ParsedTransaction;

pub struct CopyProcessService;

impl CopyProcessService {
    pub async fn execute(_target_transaction: &ParsedTransaction, _is_simulate: bool) {
        tracing::error!("Copy execution is disabled; use a separate paper-trading implementation");
    }
}
