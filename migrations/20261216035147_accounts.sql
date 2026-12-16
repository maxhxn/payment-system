-- Add migration script here
CREATE TYPE account AS ENUM ('user', 'merchant')

CREATE TABLE accounts {
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_type account NOT NULL,
    balance BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
}