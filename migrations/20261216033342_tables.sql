-- Add migration script here
-- accounts
CREATE TYPE account AS ENUM ('user', 'merchant');
CREATE DOMAIN currency_code AS CHAR(3) CHECK (VALUE ~ '^[A-Z]{3}$');
CREATE TABLE merchants (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),

);
CREATE TABLE accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_type account NOT NULL,
    currency currency_code NOT NULL,
    balance BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
    UNIQUE (id, currency)
);

-- ledger
CREATE TYPE entry AS ENUM ('credit', 'debit');
CREATE DOMAIN positive_amount AS BIGINT CHECK (VALUE > 0);

CREATE TABLE ledger (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    txn_id UUID NOT NULL,
    account_id UUID NOT NULL REFERENCES accounts (id),
    entry_type entry NOT NULL,
    amount positive_amount NOT NULL,
    currency currency_code NOT NULL REFERENCES accounts (currency),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (txn_id, account_id, entry_type)
);

CREATE INDEX ledger_account_created_idx ON ledger (account_id, created_at);
CREATE INDEX ledger_txn_idx ON ledger (txn_id);

-- snapshots
CREATE TABLE balance_snapshots (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    balance BIGINT NOT NULL,         
    as_of TIMESTAMPTZ NOT NULL,     
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (account_id, as_of)
);

-- payment_event table
CREATE TABLE payment_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    checkout_id UUID NOT NULL,
    payer_account_id UUID NOT NULL REFERENCES accounts (id),
    request_hash BYTEA NOT NULL,
    payload JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
)

CREATE INDEX payment_events_payer_idx ON payment_events (payer_account_id, created_at DESC);

-- payment_order table 
CREATE TYPE state AS ENUM ('not_started', 'pending', 'success', 'failed')

CREATE TABLE payment_orders (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    event_id UUID NOT NULL REFERENCES payment_events (id),
    merchant_account_id UUID NOT NULL REFERENCES accounts (id),
    amount positive_amount NOT NULL,
    currency currency_code NOT NULL,
    status state NOT NULL DEFAULT 'not_started',
    redirect_url TEXT,
    psp_reference UUID,
    failure_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
)

CREATE INDEX payment_orders_event_idx    ON payment_orders (event_id);
CREATE INDEX payment_orders_merchant_idx ON payment_orders (merchant_account_id, created_at DESC);
CREATE INDEX payment_orders_pending_idx  ON payment_orders (created_at) WHERE status = 'pending';
