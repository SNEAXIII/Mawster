import uuid

from pydantic import BaseModel, ConfigDict

from src.dto.mixins import ChampionRef, PlayerIdentity, SagaRoles
from src.enums.AttackerUnavailableReason import AttackerUnavailableReason
from src.enums.AttackPreference import AttackPreference


class MatchupReferenceFightResponse(BaseModel):
    """Who beat whom, for display. An Imported Fight Record carries no ranks."""

    model_config = ConfigDict(from_attributes=True)

    is_imported: bool
    attacker_stars: int | None = None
    attacker_rank: int | None = None
    attacker_ascension: int | None = None
    defender_stars: int | None = None
    defender_rank: int | None = None
    defender_ascension: int | None = None


class SupportUseResponse(ChampionRef):
    """A Synergy Carrier or Prefight champion, and how many of the counted fights had it."""

    fight_count: int


class SuggestedPlayerResponse(PlayerIdentity):
    champion_user_id: uuid.UUID
    rarity: str
    ascension: int
    signature: int
    attack_preference: AttackPreference
    has_fought: bool
    unavailable_reason: AttackerUnavailableReason | None = None


class SuggestedAttackerResponse(ChampionRef, SagaRoles):
    champion_alias: str | None = None
    success_rate: float
    fight_count: int
    ko_count: int
    node_fight_count: int
    seasons: list[int]
    tiers: list[int]
    reference_fight: MatchupReferenceFightResponse
    synergy_carriers: list[SupportUseResponse]
    prefights: list[SupportUseResponse]
    players: list[SuggestedPlayerResponse]


class SuggestedAttackersResponse(BaseModel):
    """`all_nodes` is what was applied: also true when `is_fallback` widened the search."""

    all_nodes: bool
    is_fallback: bool
    items: list[SuggestedAttackerResponse]
