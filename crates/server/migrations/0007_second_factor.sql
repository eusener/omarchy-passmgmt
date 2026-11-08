-- Chaves de segurança: segundo fator para registrar dispositivos e o
-- registro de chaves assinado pela conta depois que um dispositivo o altera
-- (método de desbloqueio FIDO2 novo ou removido).
ALTER TABLE accounts ADD COLUMN key_record_signature BYTEA;
ALTER TABLE webauthn_credentials ADD COLUMN name TEXT NOT NULL DEFAULT '';

-- Estado de uma cerimônia WebAuthn em andamento (cadastro ou login), por
-- poucos minutos.
CREATE TABLE webauthn_challenges (
    challenge_id TEXT PRIMARY KEY,
    account_id   TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    kind         TEXT NOT NULL,
    state        JSONB NOT NULL,
    name         TEXT NOT NULL DEFAULT '',
    expires_at   TIMESTAMPTZ NOT NULL
);
