import uuid
from typing import TYPE_CHECKING, Optional

import sqlalchemy as sa
from sqlmodel import Field, Relationship

from src.enums.FightStatus import FightStatus
from src.enums.WarBoost import WarBoost
from src.models.Base import (
    FK_CHAMPION_USER,
    Ascension,
    ChampionFk,
    KoCount,
    PlacedByFk,
    Rank,
    Stars,
    TimestampMixin,
    UUIDBase,
    WarCoords,
    WarFk,
)

if TYPE_CHECKING:
    from src.models.champion.Champion import Champion
    from src.models.champion.ChampionUser import ChampionUser
    from src.models.user.GameAccount import GameAccount
    from src.models.war.War import War


class WarDefensePlacement(
    UUIDBase, PlacedByFk, ChampionFk, TimestampMixin, WarFk, WarCoords, table=True
):
    __tablename__ = "war_defense_placement"
    __table_args__ = (
        sa.UniqueConstraint("war_id", "battlegroup", "node_number", name="uq_war_defense_node"),
    )

    stars: Stars
    rank: Rank
    ascension: Ascension = 0
    attacker_champion_user_id: uuid.UUID | None = Field(default=None, foreign_key=FK_CHAMPION_USER)
    assist_champion_user_id: uuid.UUID | None = Field(default=None, foreign_key=FK_CHAMPION_USER)
    ko_count: KoCount = 0
    assist_ko_count: KoCount = 0
    war_boost: WarBoost | None = Field(default=None)
    has_defense_boost: bool = Field(default=False)
    has_power_boost: bool = Field(default=False)
    has_specials_boost: bool = Field(default=False)
    fight_status: FightStatus = Field(
        default=FightStatus.PENDING,
        sa_column_kwargs={"server_default": FightStatus.PENDING.name},
    )
    is_planning_error: bool = Field(default=False)

    # Relations
    war: "War" = Relationship(back_populates="placements")
    champion: "Champion" = Relationship(
        sa_relationship_kwargs={"foreign_keys": "[WarDefensePlacement.champion_id]"},
    )
    placed_by: Optional["GameAccount"] = Relationship(
        sa_relationship_kwargs={"foreign_keys": "[WarDefensePlacement.placed_by_id]"},
    )
    attacker_champion_user: Optional["ChampionUser"] = Relationship(
        sa_relationship_kwargs={"foreign_keys": "[WarDefensePlacement.attacker_champion_user_id]"},
    )
    assist_champion_user: Optional["ChampionUser"] = Relationship(
        sa_relationship_kwargs={"foreign_keys": "[WarDefensePlacement.assist_champion_user_id]"},
    )
