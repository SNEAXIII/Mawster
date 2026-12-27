"""How well each Champion did against one defender, computed from its counted fights."""

import uuid
from collections import Counter, defaultdict
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from datetime import datetime

from src.enums.AttackPreference import AttackPreference
from src.models.champion.Champion import Champion
from src.models.champion.ChampionUser import ChampionUser
from src.services.alliance.war.WarService import AttackerAvailability


@dataclass(frozen=True, kw_only=True)
class CountedFight:
    """One fight against the defender. An import has no Player, Tier or ranks."""

    champion: Champion
    node_number: int
    ko_count: int
    season_number: int
    created_at: datetime
    is_imported: bool = False
    game_account_id: uuid.UUID | None = None
    tier: int | None = None
    attacker_stars: int | None = None
    attacker_rank: int | None = None
    attacker_ascension: int | None = None
    defender_stars: int | None = None
    defender_rank: int | None = None
    defender_ascension: int | None = None
    # Distinct champions: two Players can bring the same Prefight to one node.
    synergy_carriers: Sequence[Champion] = ()
    prefights: Sequence[Champion] = ()


@dataclass(frozen=True)
class SupportUse:
    champion: Champion
    fight_count: int


@dataclass(frozen=True, kw_only=True)
class MatchupSuccess:
    champion: Champion
    success_rate: float
    fight_count: int
    ko_count: int
    node_fight_count: int
    seasons: list[int]
    tiers: list[int]
    reference_fight: CountedFight
    synergy_carriers: list[SupportUse]
    prefights: list[SupportUse]


@dataclass(frozen=True)
class FightScope:
    fights: list[CountedFight]
    all_nodes: bool
    is_fallback: bool


def scope_fights(fights: Sequence[CountedFight], node_number: int, all_nodes: bool) -> FightScope:
    """Keep the node's fights, or every fight when asked to or when the node has none."""
    if all_nodes:
        return FightScope(list(fights), all_nodes=True, is_fallback=False)
    on_node = [fight for fight in fights if fight.node_number == node_number]
    if not on_node:
        return FightScope(list(fights), all_nodes=True, is_fallback=True)
    return FightScope(on_node, all_nodes=False, is_fallback=False)


def success_rate(ko_counts: Sequence[int]) -> float:
    """Success Rate of at least one fight. Not the war statistics' ratio, see CONTEXT.md."""
    deathless = ko_counts.count(0)
    # Multiplied first: 29 / 100 * 100 is 28.999..., which the front would round down to 28.
    return deathless * 100 / (deathless + sum(ko_counts))


def reference_fight(fights: Sequence[CountedFight]) -> CountedFight:
    """The latest deathless, otherwise the latest fight."""
    # Season first: an import is created long after it was fought.
    return max(fights, key=lambda f: (f.ko_count == 0, f.season_number, f.created_at))


def support_uses(supports: Iterable[Sequence[Champion]]) -> list[SupportUse]:
    """How many fights each champion supported, most used first. One sequence per fight."""
    champions = [champion for fight in supports for champion in fight]
    by_id = {champion.id: champion for champion in champions}
    counts = Counter(champion.id for champion in champions)
    uses = [SupportUse(by_id[champion_id], count) for champion_id, count in counts.items()]
    return sorted(uses, key=lambda use: (-use.fight_count, use.champion.name))


def rank_matchups(fights: Iterable[CountedFight], node_number: int) -> list[MatchupSuccess]:
    """One entry per attacking Champion, best Success Rate first."""
    by_champion: dict[uuid.UUID, list[CountedFight]] = defaultdict(list)
    for fight in fights:
        by_champion[fight.champion.id].append(fight)
    matchups = [
        MatchupSuccess(
            champion=group[0].champion,
            success_rate=success_rate([f.ko_count for f in group]),
            fight_count=len(group),
            ko_count=sum(f.ko_count for f in group),
            node_fight_count=sum(f.node_number == node_number for f in group),
            seasons=sorted({f.season_number for f in group}),
            tiers=sorted({f.tier for f in group if f.tier is not None}),
            reference_fight=reference_fight(group),
            synergy_carriers=support_uses(f.synergy_carriers for f in group),
            prefights=support_uses(f.prefights for f in group),
        )
        for group in by_champion.values()
    ]
    return sorted(matchups, key=lambda m: (-m.success_rate, -m.fight_count, m.champion.name))


def copy_strength(cu: ChampionUser) -> tuple[int, float]:
    """Stars first, then an ascension is worth half a rank."""
    return (cu.stars, cu.rank + cu.ascension / 2)


def rank_players(
    entries: Iterable[AttackerAvailability], fought_account_ids: set[uuid.UUID]
) -> list[AttackerAvailability]:
    """One Champion's Roster Entries, cut to each Player's best copy and put in proposal order."""

    def copy_key(entry: AttackerAvailability) -> tuple:
        cu = entry.champion_user
        return (entry.reason is None, copy_strength(cu), cu.signature)

    def player_key(entry: AttackerAvailability) -> tuple:
        cu = entry.champion_user
        stars, rank = copy_strength(cu)
        return (
            entry.reason is not None,
            cu.attack_preference == AttackPreference.DETESTED,
            entry.game_account.id not in fought_account_ids,
            -stars,
            -rank,
            cu.attack_preference != AttackPreference.PREFERRED,
            entry.game_account.game_pseudo.casefold(),
        )

    best: dict[uuid.UUID, AttackerAvailability] = {}
    for entry in entries:
        kept = best.get(entry.game_account.id)
        if kept is None or copy_key(entry) > copy_key(kept):
            best[entry.game_account.id] = entry
    return sorted(best.values(), key=player_key)
