import uuid
from typing import Any

from pydantic import BaseModel, ConfigDict, Field, model_validator

from src.dto.mixins import ChampionIdentity, RosterEntryInput, SagaRoles
from src.enums.AttackPreference import AttackPreference
from src.enums.DeletionBlocker import DeletionBlocker


class ChampionUserCreateRequest(RosterEntryInput):
    """DTO to add a champion to a game account roster."""

    game_account_id: uuid.UUID = Field(..., examples=["550e8400-e29b-41d4-a716-446655440000"])
    champion_id: uuid.UUID = Field(..., examples=["550e8400-e29b-41d4-a716-446655440001"])


class ChampionUserBulkEntry(RosterEntryInput):
    """Single entry in a bulk roster update request."""

    champion_name: str = Field(..., examples=["Spider-Man"])


class ChampionUserBulkRequest(BaseModel):
    """DTO to add multiple champions to a game account roster at once."""

    game_account_id: uuid.UUID = Field(..., examples=["550e8400-e29b-41d4-a716-446655440000"])
    champions: list[ChampionUserBulkEntry] = Field(..., min_length=1)


class AttackPreferenceUpdateRequest(BaseModel):
    """DTO to set the Attack Preference of a roster entry."""

    attack_preference: AttackPreference


class ChampionUserResponse(BaseModel):
    """DTO for a champion-user roster entry."""

    model_config = ConfigDict(from_attributes=True)

    id: uuid.UUID
    game_account_id: uuid.UUID
    champion_id: uuid.UUID
    rarity: str
    signature: int
    attack_preference: AttackPreference = AttackPreference.NEUTRAL
    ascension: int = 0


class ChampionUserDetailResponse(ChampionUserResponse, ChampionIdentity, SagaRoles):
    """Roster entry with champion details for display.
    Extends ChampionUserResponse with champion-level fields."""

    is_ascendable: bool = False
    alias: str | None = None
    deletion_blocker: DeletionBlocker | None = None

    @model_validator(mode="before")
    @classmethod
    def flatten_champion(cls, data: Any) -> Any:
        """Flatten the nested `.champion` relationship into top-level fields."""
        if isinstance(data, dict):
            return data
        return {
            "id": data.id,
            "game_account_id": data.game_account_id,
            "champion_id": data.champion_id,
            "rarity": data.rarity,
            "signature": data.signature,
            "attack_preference": data.attack_preference,
            "ascension": data.ascension,
            "is_ascendable": data.champion.is_ascendable,
            "champion_name": data.champion.name,
            "champion_class": data.champion.champion_class,
            "alias": data.champion.alias,
            "image_url": data.champion.image_url,
        }
