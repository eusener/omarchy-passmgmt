-- Época vigente de cada cofre, derivada das entradas `rotate_epoch` do log
-- de membros. O servidor recusa escritas de itens em épocas encerradas, para
-- que um cliente atrasado não envie algo que os outros rejeitariam.
ALTER TABLE vaults ADD COLUMN epoch INTEGER NOT NULL DEFAULT 0;
