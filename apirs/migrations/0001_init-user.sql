CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TYPE user_role AS ENUM ('super_admin', 'admin', 'user');

CREATE TABLE IF NOT Exists "user" (
    id                 UUID        PRIMARY KEY DEFAULT uuidv7(),
    login              VARCHAR(30) NOT NULL UNIQUE,
    email_hash         TEXT        UNIQUE,
    email_hash_version INTEGER     NOT NULL DEFAULT 1,
    role               user_role   NOT NULL DEFAULT 'user',
    discord_id         TEXT        UNIQUE,
    google_id          TEXT        UNIQUE,
    disabled_at        TIMESTAMPTZ,
    deleted_at         TIMESTAMPTZ,
    last_login_date    TIMESTAMPTZ,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT user_login_length CHECK (char_length(login) BETWEEN 3 AND 30),
    CONSTRAINT user_login_charset CHECK (login ~ '^[a-zA-Z0-9]+$')
);