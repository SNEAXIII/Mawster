import importlib

from src.security import secrets as secrets_module
from src.security.secrets import Settings

PROD_ENV = {
    "MODE": "prod",
    "VISION_ENABLED": "0",
    "POSTGRES_DB": "db",
    "POSTGRES_USER": "user",
    "POSTGRES_PASSWORD": "password",
    "POSTGRES_PORT": "5432",
    "SECRET_KEY": "key",
    "ACCESS_TOKEN_EXPIRE_MINUTES": "60",
    "REFRESH_TOKEN_EXPIRE_DAYS": "7",
    "ALLOWED_ORIGINS": "https://front.test",
    "API_PORT": "8000",
    "EMAIL_PEPPER": "pepper",
    "DISCORD_CLIENT_ID": "discord-id",
    "GOOGLE_CLIENT_ID": "google-id",
}


def test_prod_boots_without_the_client_secrets(tmp_path, monkeypatch):
    for name, value in PROD_ENV.items():
        monkeypatch.setenv(name, value)
    monkeypatch.delenv("DISCORD_CLIENT_SECRET", raising=False)
    monkeypatch.delenv("GOOGLE_CLIENT_SECRET", raising=False)
    monkeypatch.chdir(tmp_path)  # away from a local api.env
    try:
        reloaded = importlib.reload(secrets_module)
        assert reloaded.IS_PROD is True
        assert reloaded.SECRET.DISCORD_CLIENT_SECRET is None
        assert reloaded.SECRET.GOOGLE_CLIENT_SECRET is None
    finally:
        monkeypatch.undo()
        importlib.reload(secrets_module)


def test_client_secrets_are_read_from_the_swarm_files(tmp_path, monkeypatch):
    monkeypatch.delenv("DISCORD_CLIENT_SECRET", raising=False)
    monkeypatch.delenv("GOOGLE_CLIENT_SECRET", raising=False)
    (tmp_path / "mawster_discord_client_secret").write_text("discord\n", encoding="utf-8")
    (tmp_path / "mawster_google_client_secret").write_text("google\n", encoding="utf-8")
    settings = Settings(_env_file=None, _secrets_dir=tmp_path)
    assert settings.DISCORD_CLIENT_SECRET == "discord"
    assert settings.GOOGLE_CLIENT_SECRET == "google"
