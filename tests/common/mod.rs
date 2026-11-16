use anyhow::{Context, Result};
use serde_json::Value;
use yellowstone_grpc_proto::{
    geyser::{SubscribeUpdateTransaction, SubscribeUpdateTransactionInfo},
    prelude::*,
};

// Adapter for captured getTransaction(encoding=json) responses. No RPC or signer.
pub fn from_rpc(value: &Value) -> Result<SubscribeUpdateTransaction> {
    let result = value
        .get("result")
        .filter(|v| !v.is_null())
        .context("RPC result missing")?;
    let tx = &result["transaction"];
    let message = &tx["message"];
    let meta = &result["meta"];
    let bytes = |v: &Value| -> Result<Vec<u8>> {
        Ok(bs58::decode(v.as_str().context("expected base58 string")?).into_vec()?)
    };
    let keys = |v: &Value| -> Result<Vec<Vec<u8>>> {
        v.as_array().into_iter().flatten().map(&bytes).collect()
    };
    let indices = |v: &Value| -> Result<Vec<u8>> {
        v.as_array()
            .context("expected instruction accounts")?
            .iter()
            .map(|i| Ok(u8::try_from(i.as_u64().context("expected account index")?)?))
            .collect()
    };
    let balances = |v: &Value| -> Result<Vec<TokenBalance>> {
        v.as_array()
            .into_iter()
            .flatten()
            .map(|b| {
                Ok(TokenBalance {
                    account_index: b["accountIndex"].as_u64().context("balance index")? as u32,
                    mint: b["mint"].as_str().context("balance mint")?.into(),
                    owner: b["owner"].as_str().unwrap_or_default().into(),
                    program_id: b["programId"].as_str().unwrap_or_default().into(),
                    ui_token_amount: Some(UiTokenAmount {
                        decimals: b["uiTokenAmount"]["decimals"]
                            .as_u64()
                            .context("decimals")? as u32,
                        amount: b["uiTokenAmount"]["amount"]
                            .as_str()
                            .context("amount")?
                            .into(),
                        ..Default::default()
                    }),
                })
            })
            .collect()
    };
    let instructions = message["instructions"]
        .as_array()
        .context("instructions missing")?
        .iter()
        .map(|ix| {
            Ok(CompiledInstruction {
                program_id_index: ix["programIdIndex"].as_u64().context("program index")? as u32,
                accounts: indices(&ix["accounts"])?,
                data: bytes(&ix["data"])?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let inner_instructions = meta["innerInstructions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| {
            Ok(InnerInstructions {
                index: g["index"].as_u64().context("inner group index")? as u32,
                instructions: g["instructions"]
                    .as_array()
                    .context("inner instructions")?
                    .iter()
                    .map(|ix| {
                        Ok(InnerInstruction {
                            program_id_index: ix["programIdIndex"]
                                .as_u64()
                                .context("inner program index")?
                                as u32,
                            accounts: indices(&ix["accounts"])?,
                            data: bytes(&ix["data"])?,
                            stack_height: ix["stackHeight"].as_u64().map(|s| s as u32),
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(SubscribeUpdateTransaction {
        slot: result["slot"].as_u64().context("slot")?,
        transaction: Some(SubscribeUpdateTransactionInfo {
            signature: bytes(&tx["signatures"][0])?,
            transaction: Some(Transaction {
                signatures: keys(&tx["signatures"])?,
                message: Some(Message {
                    account_keys: keys(&message["accountKeys"])?,
                    instructions,
                    versioned: result["version"] != "legacy",
                    ..Default::default()
                }),
            }),
            meta: Some(TransactionStatusMeta {
                fee: meta["fee"].as_u64().context("fee")?,
                err: if meta["err"].is_null() {
                    None
                } else {
                    Some(TransactionError { err: serde_json::to_vec(&meta["err"])? })
                },
                inner_instructions,
                log_messages: meta["logMessages"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|s| s.as_str().unwrap_or_default().to_owned())
                    .collect(),
                loaded_writable_addresses: keys(&meta["loadedAddresses"]["writable"])?,
                loaded_readonly_addresses: keys(&meta["loadedAddresses"]["readonly"])?,
                pre_token_balances: balances(&meta["preTokenBalances"])?,
                post_token_balances: balances(&meta["postTokenBalances"])?,
                ..Default::default()
            }),
            ..Default::default()
        }),
    })
}
