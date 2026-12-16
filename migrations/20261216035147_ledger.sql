-- Add migration script here
CREATE TYPE entry AS ENUM ('credit', 'debit');

CREATE DOMAIN positive_amount AS BIGINT CHECK (VALUE > 0);

CREATE TABLE ledger {
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    txn_id UUID NOT NULL,
    account_id UUID REFERENCES accounts (id),
    entry_type entry NOT NULL,
    amount positive_amount NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()  
}
