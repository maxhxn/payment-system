# Payment System

A Rust payment service with a double-entry ledger, merchant wallets, idempotent payment creation, asynchronous PSP settlement, and periodic reconciliation. A mock PSP is included so the full payment lifecycle can be exercised locally.

## Architecture

![V1 architecture](diagrams/ps_v1.png)

- **`payment-system`** — Axum HTTP API, PostgreSQL persistence, double-entry ledger, and background reconciliation worker.
- **`mock-psp`** — in-memory PSP simulator that creates payment sessions, settles asynchronously, and delivers webhooks with retries.

Payment lifecycle: `POST /ps/v1/payments` validates and persists an event with its orders, creates one PSP session per order, and returns redirect URLs. `POST /webhooks/psp` finalizes each order and posts a balanced ledger transaction.

## Design decisions

- **Integer minor units.** API amounts are parsed as `Decimal` with an ISO-4217 currency and scaled to `i64` minor units via the currency exponent (`src/models/money.rs`). All storage, ledger rows, and PSP payloads use integers, eliminating floating-point rounding; currency is checked against both accounts at posting time.
- **Append-only double-entry ledger.** Each settled order produces one debit/credit pair keyed by `txn_id = order_id`, with `UNIQUE (txn_id, account_id, entry_type)` preventing duplicate entries (`migrations/`). `accounts.balance` is a denormalized cache updated in the same transaction that inserts the ledger rows.
- **Pessimistic locking with an in-transaction invariant.** `post_txn` (`src/ledger/ops.rs`) locks payer and merchant rows with `SELECT ... FOR UPDATE`, checks currency and funds, then rolls back unless the transaction's debit/credit net is zero. This keeps concurrent transfers correct without optimistic versioning.
- **Reconciliation as a separate invariant.** Because balances are cached, an hourly `REPEATABLE READ READ ONLY` sweep checks per-transaction balance and account balance against the ledger sum, and a daily job records delayed-cutoff balance snapshots (`src/ledger/worker.rs`). Drift is detected instead of assumed impossible.
- **Idempotency at both boundaries.** `checkout_id` is unique and paired with a SHA-256 hash of the canonically sorted request (`src/models/payment.rs`): exact replays return the existing event, conflicting payloads return `409`. Webhooks ignore duplicate terminal-state deliveries, and the ledger unique constraint makes double posting impossible.
- **No distributed transaction with the PSP.** The database transaction commits before outbound PSP calls; settlement completes later via webhook (`src/handlers/paymenthandlers.rs`). Orders move through `not_started → pending → success | failed`, trading cross-service atomicity for availability and clear recovery states.
- **Typed domain errors.** `AmountError`, `PaymentRequestError`, and `LedgerError` (`thiserror`) are mapped to `ApiError` (`src/handlers/error.rs`), keeping domain logic independent of HTTP and responses uniform as `{"error": ...}`.

## API

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/ps/v1/health` | Service health |
| `GET` | `/ps/v1/metrics` | In-process counters |
| `POST` | `/ps/v1/payments` | Create payment event and PSP sessions |
| `GET` | `/ps/v1/orders/:order_id` | Fetch order status and redirect URL |
| `POST` | `/webhooks/psp` | Receive PSP settlement notifications |

The mock PSP exposes `/health`, `/metrics`, `POST /psp/v1/sessions`, and `GET /psp/v1/sessions/:psp_reference`.

## Running locally

```bash
docker compose up --build
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets
```

Configuration is documented in `.env.example`. The mock PSP declines amounts whose minor units end in `13` (e.g. `"10.13"` USD) for deterministic failure testing.

MVP scope: no endpoint authentication, no HMAC verification on webhooks, and no sweep of orders stuck in `pending`.

## Roadmap (V2)

- Kafka integration
- performance and load testing
- additional engineering improvements.
