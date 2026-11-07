-- Revogações de dispositivo assinadas pela conta, distribuídas aos outros
-- dispositivos para que deixem de aceitar a chave revogada.
CREATE TABLE device_revocations (
    account_id TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    device_id  TEXT NOT NULL,
    revocation BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, device_id)
);
