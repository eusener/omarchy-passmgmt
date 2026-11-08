-- Declarações de troca de chave (fluxo de conta comprometida), assinadas pela
-- chave antiga e pela nova. Outras contas seguem a cadeia a partir da chave
-- que fixaram; o servidor só guarda e repassa.
CREATE TABLE key_changes (
    account_id  TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    generation  INTEGER NOT NULL,
    statement   BYTEA NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, generation)
);
