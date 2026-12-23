CREATE TABLE admin (
    id             INTEGER PRIMARY KEY CHECK (id = 1),
    password_hash  TEXT    NOT NULL,
    -- base32 TOTP secret, sealed with HATO_DATA_KEY
    totp_secret    TEXT    NOT NULL,
    -- last accepted TOTP time step, so a code can't be used twice
    totp_last_step INTEGER NOT NULL DEFAULT 0,
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL
);

CREATE TABLE session (
    -- SHA-256 of the cookie value; the value itself is never stored
    id_hash      TEXT    PRIMARY KEY,
    created_at   INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    user_agent   TEXT
);

CREATE TABLE app (
    id                  INTEGER PRIMARY KEY,
    bundle_id           TEXT    NOT NULL UNIQUE,
    name                TEXT    NOT NULL,
    allow_production    INTEGER NOT NULL DEFAULT 1,
    allow_sandbox       INTEGER NOT NULL DEFAULT 1,
    banner_title        TEXT    NOT NULL,
    banner_body         TEXT    NOT NULL,
    ticket_limit_hour   INTEGER NOT NULL DEFAULT 60,
    app_limit_minute    INTEGER NOT NULL DEFAULT 600,
    attest_required     INTEGER NOT NULL DEFAULT 0,
    enabled             INTEGER NOT NULL DEFAULT 1,
    created_at          INTEGER NOT NULL
);

CREATE TABLE ticket (
    id           TEXT    PRIMARY KEY,
    app_id       INTEGER NOT NULL REFERENCES app (id) ON DELETE CASCADE,
    environment  TEXT    NOT NULL,
    issued_at    INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL,
    last_used_at INTEGER,
    push_count   INTEGER NOT NULL DEFAULT 0,
    -- active | revoked | unregistered
    status       TEXT    NOT NULL DEFAULT 'active'
);
CREATE INDEX ticket_app ON ticket (app_id);
CREATE INDEX ticket_issued ON ticket (issued_at);

CREATE TABLE delivery (
    id           INTEGER PRIMARY KEY,
    created_at   INTEGER NOT NULL,
    app_id       INTEGER NOT NULL REFERENCES app (id) ON DELETE CASCADE,
    ticket_id    TEXT    NOT NULL,
    payload_size INTEGER NOT NULL,
    -- sent | rejected | unregistered | failed
    result       TEXT    NOT NULL,
    reason       TEXT,
    latency_ms   INTEGER
);
CREATE INDEX delivery_created ON delivery (created_at);
CREATE INDEX delivery_app ON delivery (app_id, created_at);

CREATE TABLE daily_stat (
    app_id       INTEGER NOT NULL REFERENCES app (id) ON DELETE CASCADE,
    -- UTC day, YYYY-MM-DD
    day          TEXT    NOT NULL,
    sent         INTEGER NOT NULL DEFAULT 0,
    failed       INTEGER NOT NULL DEFAULT 0,
    unregistered INTEGER NOT NULL DEFAULT 0,
    rate_limited INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (app_id, day)
);

CREATE TABLE setting (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
