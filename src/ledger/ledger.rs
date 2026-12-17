use sqlx::PgPool;

use crate::ledger::error::LedgerError;

struct LedgerEntry {
    transaction_id: uuid::Uuid,
    user_account_id: uuid::Uuid,
    merchant_account_id: uuid::Uuid,
    amount: i64,
}


const INSERT_SQL: &str = "INSERT INTO ledger (txn_id, account_id, entry_type, amount)
                          VALUES ($1, $2, $3, $4)";

const UPDATE_BALANCE_QUERY : &str= "UPDATE accounts SET balance  = balance - $1 WHERE id  = $2";

pub async fn post_txn(pool: &PgPool, entry: LedgerEntry) -> Result<(), LedgerError>{
    if entry.amount <= 0 {
        return Err(LedgerError::InvalidAmount);
    }

    let mut tx = pool.begin().await?;

    // inserting user entry
    sqlx::query(INSERT_SQL)
        .bind(entry.transaction_id)
        .bind(entry.user_account_id)
        .bind("debit")
        .bind(entry.amount)
        .execute(&mut *tx)
        .await?;
    
    // inserting merchant entry
    sqlx::query(INSERT_SQL)
        .bind(entry.transaction_id)
        .bind(entry.merchant_account_id)
        .bind("credit")
        .bind(entry.amount)
        .execute(&mut *tx)
        .await?;

    //updating user balance in accounts table
    sqlx::query(UPDATE_BALANCE_QUERY)
        .bind(entry.amount)
        .bind(entry.user_account_id)
        .execute(&mut *tx)
        .await?;

    //updating merchant balance in accounts table
    sqlx::query(UPDATE_BALANCE_QUERY)
        .bind(entry.amount)
        .bind(entry.merchant_account_id)
        .execute(&mut *tx)
        .await?;

    // validating balance for both entries
    let net: i64 = sqlx::query_scalar(
        "
            SELECT
                SUM(CASE WHEN entry_type = 'debit' THEN amount ELSE 0 END) -
                SUM(CASE WHEN entry_type = 'credit' THEN amount ELSE 0 END)
            FROM ledger
            WHERE txn_id = $1;
        "
    )
    .bind(entry.transaction_id)
    .fetch_one(&mut *tx)
    .await?;

    if net != 0 {
        tx.rollback().await?;
        return Err(LedgerError::Unbalanced { txn_id: entry.transaction_id, net })
    }

    tx.commit().await?;

    Ok(())
}

//periodic snapshot 24 hours
pub async fn snapshot(pool: &PgPool) -> Result<u64, LedgerError> {
    let result = sqlx::query(
        "WITH cutoff AS (SELECT now() - interval '1 minute' AS ts)
         INSERT INTO balance_snapshots (account_id, balance, as_of)
         SELECT a.id,
                COALESCE(SUM(CASE l.entry_type
                                 WHEN 'credit' THEN l.amount
                                 ELSE -l.amount
                             END), 0)::BIGINT,
                c.ts
         FROM accounts a
         CROSS JOIN cutoff c
         LEFT JOIN ledger l ON l.account_id = a.id AND l.created_at <= c.ts
         GROUP BY a.id, c.ts",
    )
    .execute(pool)
    .await?;

    Ok(result.rows_affected())
}

// periodic reconciliation every hour
pub async fn reconcile(pool: &PgPool) -> Result<(), LedgerError> {
    let mut tx = pool.begin().await?;
    
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;

    let unbalanced: Vec<uuid::Uuid> = sqlx::query_scalar(
        "SELECT txn_id
         FROM ledger
         GROUP BY txn_id
         HAVING COALESCE(SUM(amount) FILTER (WHERE entry_type = 'debit'), 0)
             <> COALESCE(SUM(amount) FILTER (WHERE entry_type = 'credit'), 0)",
    )
    .fetch_all(&mut *tx)
    .await?;

    let drifted:Vec<uuid::Uuid> = sqlx::query_scalar(
        "SELECT a.id AS account_id,
                a.balance AS stored,
                COALESCE(l.net, 0)::BIGINT AS computed
         FROM accounts a
         LEFT JOIN (
             SELECT account_id,
                    SUM(CASE entry_type WHEN 'credit' THEN amount ELSE -amount END) AS net
             FROM ledger
             GROUP BY account_id
         ) l ON l.account_id = a.id
         WHERE a.balance <> COALESCE(l.net, 0)",
    )
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?; 

    if !unbalanced.is_empty() {
        return Err(LedgerError::UnbalancedTransactions {txns: unbalanced});
    }
    if !drifted.is_empty() {
        return Err(LedgerError::BalanceDrift{ accounts_drifted: drifted});
    }

    Ok(())
}
