CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TYPE role AS ENUM ('SUPER_ADMIN', 'ADMIN', 'USER');

CREATE TABLE IF NOT Exists "user" (
    id                 UUID        PRIMARY KEY DEFAULT uuidv7(),
    login              VARCHAR(30) NOT NULL UNIQUE,
    email_hash         TEXT        UNIQUE,
    email_hash_version INTEGER     NOT NULL DEFAULT 1,
    role               role        NOT NULL DEFAULT 'USER',
    discord_id         TEXT        UNIQUE,
    google_id          TEXT        UNIQUE,
    disabled_at        TIMESTAMPTZ,
    deleted_at         TIMESTAMPTZ,
    last_login_date    TIMESTAMPTZ,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now()
    -- ponytail: restore the login length/charset CHECKs once rows written outside the API comply
);