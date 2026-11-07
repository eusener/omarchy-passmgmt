-- O dispositivo novo prova que é quem enviou o pedido ao buscar a resposta.
ALTER TABLE pairings ADD COLUMN fetch_token_hash BYTEA;
