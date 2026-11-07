-- Segredos do próprio servidor (por exemplo, a chave HMAC que gera respostas
-- de pré-login estáveis para e-mails inexistentes).
CREATE TABLE server_meta (
    key   TEXT PRIMARY KEY,
    value BYTEA NOT NULL
);
