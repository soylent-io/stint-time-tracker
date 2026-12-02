-- An earlier attempt of the operation got no definite answer: the provider
-- checks what it may have made before writing again.
ALTER TABLE sync_queue ADD COLUMN outcome_unknown INTEGER NOT NULL DEFAULT 0;
