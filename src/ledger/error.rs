use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    #[error("amount must be positive")]
    InvalidAmount,

    #[error("ledger out of balance for txn {txn_id}: net {net}")]
    Unbalanced { txn_id: Uuid, net: i64 },

    #[error(transparent)]
    Db(#[from] sqlx::Error),

    #[error("{} unbalanced transaction(s): {0:?}", txns.len())]
    UnbalancedTransactions { txns: Vec<Uuid> },

    #[error("{} account(s) drifted from ledger: {0:?}", accounts_drifted.len())]
    BalanceDrift { accounts_drifted: Vec<Uuid> },

    #[error("insufficient funds for account {account_id}")]
    InsufficientFunds { account_id: Uuid },

    #[error("account not found: {account_id}")]
    AccountNotFound { account_id: Uuid },
}
