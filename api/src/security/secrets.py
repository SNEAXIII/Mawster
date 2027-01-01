import logging
import os
from pathlib import Path
from typing import Self
from urllib.parse import quote

from pydantic import AliasChoices, Field, model_validator
from pydantic_settings import BaseSettings, SettingsConfigDict

api_file = "api.env"

IS_PROD = os.getenv("MODE") == "prod"
IS_TESTING = os.getenv("MODE") == "testing"
# Staging runs without RustFS or RabbitMQ: VISION_ENABLED=0 makes the vision
# settings optional there and turns the feature off, rather than refusing to boot.
VISION_ENABLED = os.getenv("VISION_ENABLED", "1").strip().lower() not in {"0", "false", "no"}
_VISION_REQUIRED = IS_PROD and VISION_ENABLED

# Where swarm mounts secrets. Absent outside a container, and pydantic warns on a missing dir.
_SECRETS_DIR = Path("/run/secrets")

_log = logging.getLogger(__name__)


def _default_database() -> int:
    """Return the default database port based on mode."""
    return 5402 if not IS_TESTING else 5403


class Settings(BaseSettings):
    POSTGRES_DB: str = Field(...) if IS_PROD else Field("mawster")
    POSTGRES_USER: str = Field(...) if IS_PROD else Field("user")
    POSTGRES_PASSWORD: str = Field(
        ... if IS_PROD else "password",
        validation_alias=AliasChoices("POSTGRES_PASSWORD", "mawster_db_password"),
    )
    POSTGRES_PORT: int = Field(...) if IS_PROD else Field(_default_database())
    # Not "localhost": on Windows it resolves to ::1, and that route stalls ~44 ms
    # once a statement outgrows a buffer - which selectinload does on a full roster.
    POSTGRES_HOST: str = Field("postgres" if IS_PROD else "127.0.0.1")
    SECRET_KEY: str = Field(
        ... if IS_PROD else "dev-secret-key_dev-secret-key_dev-secret-key",
        validation_alias=AliasChoices("SECRET_KEY", "mawster_secret_key"),
    )
    ALGORITHM: str = Field("HS256")
    ACCESS_TOKEN_EXPIRE_MINUTES: int = Field(..., le=60) if IS_PROD else Field(60, le=60)
    REFRESH_TOKEN_EXPIRE_DAYS: int = Field(..., le=30) if IS_PROD else Field(7, le=30)
    # Comma-separated CORS origins (e.g. "https://mawster.example.com").
    # Permissive default in dev; in prod it MUST be set in api.env.
    ALLOWED_ORIGINS: str = Field(...) if IS_PROD else Field("http://localhost:3000")
    API_PORT: int = Field(...) if IS_PROD else Field(8000)
    EMAIL_PEPPER: str = Field(
        ... if IS_PROD else "dev-email-pepper",
        validation_alias=AliasChoices("EMAIL_PEPPER", "mawster_email_pepper"),
    )
    EMAIL_PEPPER_VERSION: int = Field(default=1)
    # --- OAuth audience ------------------------------------------------------
    # The application an access token must have been issued to. Without this check,
    # a token issued for any other application still resolves to a valid profile, and
    # Mawster would sign a JWT for that user. Mandatory in prod: a deployment unable to
    # verify the audience must refuse to start rather than accept every token.
    DISCORD_CLIENT_ID: str = Field(
        ... if IS_PROD else "dev-discord-client-id",
        validation_alias=AliasChoices("DISCORD_CLIENT_ID", "mawster_discord_client_id"),
    )
    GOOGLE_CLIENT_ID: str = Field(
        ... if IS_PROD else "dev-google-client-id",
        validation_alias=AliasChoices("GOOGLE_CLIENT_ID", "mawster_google_client_id"),
    )
    # Optional even in prod: without its secret, a provider only loses the code flow.
    DISCORD_CLIENT_SECRET: str | None = Field(
        None,
        validation_alias=AliasChoices("DISCORD_CLIENT_SECRET", "mawster_discord_client_secret"),
    )
    GOOGLE_CLIENT_SECRET: str | None = Field(
        None,
        validation_alias=AliasChoices("GOOGLE_CLIENT_SECRET", "mawster_google_client_secret"),
    )
    # --- Vision (roster import) ---------------------------------------------
    # Left empty in prod: built from RABBITMQ_PASS below, the swarm secret holds the password only.
    RABBITMQ_URL: str = Field("" if _VISION_REQUIRED else "amqp://mawster:mawster@localhost:5672/")
    RABBITMQ_PASS: str | None = Field(
        None, validation_alias=AliasChoices("RABBITMQ_PASS", "mawster_rabbitmq_pass")
    )
    RUSTFS_ENDPOINT: str = Field(...) if _VISION_REQUIRED else Field("http://localhost:9000")
    # The endpoint the BROWSER calls to upload directly (presigned URL). Distinct from
    # RUSTFS_ENDPOINT, which stays the internal server-to-RustFS address: SigV4 signs the
    # Host header, so a URL signed for `http://rustfs:9000` is rejected
    # (SignatureDoesNotMatch) as soon as a browser sends it to the public name. Mandatory
    # in prod - without it the feature can only produce dead URLs, and a failing boot
    # beats a broken upload. In dev the two coincide: RustFS publishes 9000 on the host.
    RUSTFS_PUBLIC_ENDPOINT: str = Field(...) if _VISION_REQUIRED else Field("http://localhost:9000")
    RUSTFS_ACCESS_KEY: str = Field(
        ... if _VISION_REQUIRED else "mawster",
        validation_alias=AliasChoices("RUSTFS_ACCESS_KEY", "mawster_rustfs_access_key"),
    )
    RUSTFS_SECRET_KEY: str = Field(
        ... if _VISION_REQUIRED else "mawsterpassword",
        validation_alias=AliasChoices("RUSTFS_SECRET_KEY", "mawster_rustfs_secret_key"),
    )
    RUSTFS_BUCKET_VISION: str = Field("vision")
    RUSTFS_BUCKET_DATASET: str = Field("dataset")
    # The AMQP consumer runs in dev and in prod; disabled under MODE=testing so CI and
    # the test suite never depend on a broker, and on vision-less deployments, where
    # there is no broker to reach.
    VISION_CONSUMER_ENABLED: bool = Field(default=not IS_TESTING and VISION_ENABLED)
    # Retention window for import objects. MUST stay aligned with the lifecycle rule
    # rustfs-init sets on the vision bucket: past it the images no longer exist and an
    # import can no longer be validated honestly.
    VISION_RETENTION_DAYS: int = Field(default=7)
    model_config = SettingsConfigDict(
        env_file=api_file, secrets_dir=_SECRETS_DIR if _SECRETS_DIR.is_dir() else None
    )

    @model_validator(mode="after")
    def _build_rabbitmq_url(self) -> Self:
        if "RABBITMQ_URL" not in self.model_fields_set and self.RABBITMQ_PASS:
            password = quote(self.RABBITMQ_PASS, safe="")
            # NOSONAR S5332 below: the broker only listens on the internal overlay network.
            self.RABBITMQ_URL = f"amqp://mawster:{password}@rabbitmq:5672/"  # NOSONAR
        if not self.RABBITMQ_URL:
            msg = "RABBITMQ_URL or the mawster_rabbitmq_pass secret is required"
            raise ValueError(msg)
        return self


SECRET = Settings()


def _warn_if_weak_defaults() -> None:
    """Émet des avertissements si des valeurs par défaut faibles sont utilisées hors prod."""
    if IS_PROD:
        return  # pragma: no cover
    weak = {
        "POSTGRES_PASSWORD": ("password", SECRET.POSTGRES_PASSWORD),
        "POSTGRES_USER": ("user", SECRET.POSTGRES_USER),
    }
    for name, (default, current) in weak.items():
        if current == default:
            _log.warning(
                "⚠️  %s utilise la valeur par défaut faible '%s' — ne jamais déployer en production",
                name,
                default,
            )


_warn_if_weak_defaults()
