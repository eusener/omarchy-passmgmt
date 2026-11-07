-- Esquema inicial do servidor omapasswd.
--
-- O servidor é zero-knowledge: toda coluna BYTEA com conteúdo de usuário
-- guarda texto cifrado ou registros assinados pelos clientes. Ele só vê
-- identificadores opacos, tamanhos, horários e e-mails.

CREATE TABLE invites (
    code_hash   BYTEA PRIMARY KEY,          -- SHA-256 do código; o código só existe na mão do convidado
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at  TIMESTAMPTZ NOT NULL,
    used_at     TIMESTAMPTZ,
    used_by     TEXT,
    revoked_at  TIMESTAMPTZ,
    note        TEXT NOT NULL DEFAULT ''
);

CREATE TABLE accounts (
    account_id         TEXT PRIMARY KEY,
    email              TEXT NOT NULL UNIQUE,  -- normalizado em minúsculas
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    disabled_at        TIMESTAMPTZ,
    kdf_salt           BYTEA NOT NULL,
    kdf_memory_kib     INTEGER NOT NULL,
    kdf_iterations     INTEGER NOT NULL,
    kdf_parallelism    INTEGER NOT NULL,
    auth_verifier      TEXT NOT NULL,         -- PHC Argon2id do auth_secret
    key_record         BYTEA NOT NULL,        -- AccountKeyRecord (chaves públicas, privadas cifradas, embrulhos)
    identity_generation INTEGER NOT NULL DEFAULT 0,
    require_webauthn   BOOLEAN NOT NULL DEFAULT false,
    failed_logins      INTEGER NOT NULL DEFAULT 0,
    last_failed_at     TIMESTAMPTZ
);

CREATE TABLE account_key_changes (
    account_id     TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    new_generation INTEGER NOT NULL,
    statement      BYTEA NOT NULL,            -- KeyChangeStatement assinada pelas chaves antiga e nova
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, new_generation)
);

CREATE TABLE devices (
    device_id     TEXT PRIMARY KEY,
    account_id    TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    name          TEXT NOT NULL,
    kind          TEXT NOT NULL,
    public_key    BYTEA,                      -- chave de dispositivo
    certificate   BYTEA,                      -- certificado assinado pela conta
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoked_at    TIMESTAMPTZ,
    revoked_reason TEXT
);
CREATE INDEX devices_account ON devices(account_id);

CREATE TABLE sessions (
    token_hash  BYTEA PRIMARY KEY,            -- SHA-256 do token; o token só existe no cliente
    device_id   TEXT NOT NULL REFERENCES devices(device_id) ON DELETE CASCADE,
    account_id  TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at  TIMESTAMPTZ NOT NULL
);
CREATE INDEX sessions_device ON sessions(device_id);

CREATE TABLE webauthn_credentials (
    credential_id BYTEA PRIMARY KEY,
    account_id    TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    passkey       JSONB NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE unlock_methods (
    account_id  TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    method_id   TEXT NOT NULL,
    data        BYTEA NOT NULL,               -- id da credencial FIDO2, salt (o embrulho fica no key_record)
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, method_id)
);

CREATE TABLE pairings (
    pairing_id   TEXT PRIMARY KEY,
    account_id   TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    offer        BYTEA NOT NULL,              -- chave pública efêmera do dispositivo logado
    request      BYTEA,                       -- encapsulamento do dispositivo novo
    response     BYTEA,                       -- Secret Key cifrada, enviada pelo dispositivo logado
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at   TIMESTAMPTZ NOT NULL,
    consumed_at  TIMESTAMPTZ
);

CREATE TABLE vaults (
    vault_id    TEXT PRIMARY KEY,
    created_by  TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Visão do servidor sobre membros, derivada do log assinado para aplicar
-- permissões; os clientes nunca confiam nela, verificam o log.
CREATE TABLE vault_members (
    vault_id    TEXT NOT NULL REFERENCES vaults(vault_id) ON DELETE CASCADE,
    account_id  TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    permission  TEXT NOT NULL CHECK (permission IN ('read', 'write', 'manage')),
    added_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (vault_id, account_id)
);
CREATE INDEX vault_members_account ON vault_members(account_id);

-- Log de membros e épocas, assinado. Nunca é podado.
CREATE TABLE member_log (
    vault_id   TEXT NOT NULL REFERENCES vaults(vault_id) ON DELETE CASCADE,
    seq        BIGINT NOT NULL,
    entry      BYTEA NOT NULL,
    hash       BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (vault_id, seq)
);

CREATE TABLE vault_grants (
    vault_id   TEXT NOT NULL REFERENCES vaults(vault_id) ON DELETE CASCADE,
    epoch      INTEGER NOT NULL,
    recipient  TEXT NOT NULL,
    grant_data BYTEA NOT NULL,               -- entrega assinada pelo concedente
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (vault_id, epoch, recipient)
);

-- Log de itens: cada entrada é uma revisão assinada pelo autor.
CREATE TABLE item_log (
    vault_id    TEXT NOT NULL REFERENCES vaults(vault_id) ON DELETE CASCADE,
    seq         BIGINT NOT NULL,
    item_id     TEXT NOT NULL,
    rev         BIGINT NOT NULL,
    epoch       INTEGER NOT NULL,
    author      TEXT NOT NULL,
    entry       BYTEA NOT NULL,              -- entrada assinada (inclui hash do texto cifrado)
    envelope    BYTEA NOT NULL,              -- texto cifrado do item
    deleted     BOOLEAN NOT NULL DEFAULT false,
    conflict    BOOLEAN NOT NULL DEFAULT false,
    hash        BYTEA NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (vault_id, seq)
);
CREATE INDEX item_log_item ON item_log(vault_id, item_id, rev);

CREATE TABLE checkpoints (
    vault_id   TEXT NOT NULL REFERENCES vaults(vault_id) ON DELETE CASCADE,
    seq        BIGINT NOT NULL,
    checkpoint BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (vault_id, seq)
);

CREATE TABLE attachments (
    attachment_id TEXT PRIMARY KEY,
    vault_id      TEXT NOT NULL REFERENCES vaults(vault_id) ON DELETE CASCADE,
    uploaded_by   TEXT NOT NULL,
    data          BYTEA NOT NULL,
    size          BIGINT NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
