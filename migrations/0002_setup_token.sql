-- The one-time setup token from `hato setup-token`, while no admin exists. Only its SHA-256 is stored.
CREATE TABLE setup_token (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    token_hash TEXT    NOT NULL,
    expires_at INTEGER NOT NULL
);
