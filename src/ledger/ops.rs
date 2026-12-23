use sqlx::PgPool;

use crate::{ledger::error::LedgerError, models::ledger::LedgerEntry};

const INSERT_SQL: &str = "INSERT INTO ledger (txn_id, account_id, entry_type, amount, currency)
                          VALUES ($1, $2, $3::entry_type_enum, $4, $5)";

pub async fn post_txn(pool: &PgPool, entry: &LedgerEntry) -> Result<(), LedgerError> {
    if entry.amount <= 0 {
        return Err(LedgerError::InvalidAmount);
    }
    if entry.payer_account_id == entry.merchant_account_id {
        return Err(LedgerError::Unbalanced {
            txn_id: entry.transaction_id,
            net: 0,
        });
    }

    let mut tx = pool.begin().await?;

    let payer: Option<(i64, String)> =
        sqlx::query_as("SELECT balance, currency::text FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(entry.payer_account_id)
            .fetch_optional(&mut *tx)
            .await?;
    let (payer_balance, payer_currency) = payer.ok_or(LedgerError::AccountNotFound {
        account_id: entry.payer_account_id,
    })?;

    let merchant: Option<(i64, String)> =
        sqlx::query_as("SELECT balance, currency::text FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(entry.merchant_account_id)
            .fetch_optional(&mut *tx)
            .await?;
    let (_merchant_balance, merchant_currency) = merchant.ok_or(LedgerError::AccountNotFound {
        account_id: entry.merchant_account_id,
    })?;

    let currency = entry.currency.code();
    if payer_currency != currency || merchant_currency != currency {
        return Err(LedgerError::Unbalanced {
            txn_id: entry.transaction_id,
            net: 0,
        });
    }
    if payer_balance < entry.amount {
        return Err(LedgerError::InsufficientFunds {
            account_id: entry.payer_account_id,
        });
    }

    // inserting user entry
    sqlx::query(INSERT_SQL)
        .bind(entry.transaction_id)
        .bind(entry.payer_account_id)
        .bind("debit")
        .bind(entry.amount)
        .bind(currency)
        .execute(&mut *tx)
        .await?;

    // inserting merchant entry
    sqlx::query(INSERT_SQL)
        .bind(entry.transaction_id)
        .bind(entry.merchant_account_id)
        .bind("credit")
        .bind(entry.amount)
        .bind(currency)
        .execute(&mut *tx)
        .await?;

    //updating payer balance
    sqlx::query("UPDATE accounts SET balance = balance - $1 WHERE id = $2")
        .bind(entry.amount)
        .bind(entry.payer_account_id)
        .execute(&mut *tx)
        .await?;

    //updating merchant balance
    sqlx::query("UPDATE accounts SET balance = balance + $1 WHERE id = $2")
        .bind(entry.amount)
        .bind(entry.merchant_account_id)
        .execute(&mut *tx)
        .await?;

    // validating balance for both entries
    let net: i64 = sqlx::query_scalar(
        "
            SELECT
                COALESCE(SUM(CASE WHEN entry_type = 'debit' THEN amount ELSE 0 END), 0) -
                COALESCE(SUM(CASE WHEN entry_type = 'credit' THEN amount ELSE 0 END), 0)
            FROM ledger
            WHERE txn_id = $1
        ",
    )
    .bind(entry.transaction_id)
    .fetch_one(&mut *tx)
    .await?;

    if net != 0 {
        tx.rollback().await?;
        return Err(LedgerError::Unbalanced {
            txn_id: entry.transaction_id,
            net,
        });
    }

    tx.commit().await?;
    Ok(())
}

//periodic snapshot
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
         GROUP BY a.id, c.ts
         ON CONFLICT (account_id, as_of) DO NOTHING",
    )
    .execute(pool)
    .await?;

    Ok(result.rows_affected())
}

// periodic reconciliation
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

    let drifted: Vec<uuid::Uuid> = sqlx::query_scalar(
        "SELECT a.id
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
        return Err(LedgerError::UnbalancedTransactions { txns: unbalanced });
    }
    if !drifted.is_empty() {
        return Err(LedgerError::BalanceDrift {
            accounts_drifted: drifted,
        });
    }

    Ok(())
}
