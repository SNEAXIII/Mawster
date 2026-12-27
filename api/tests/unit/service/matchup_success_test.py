"""Unit tests for the pure Success Rate, ordering and reference fight rules (no database)."""

from datetime import UTC, datetime

import pytest

from src.enums.AttackerUnavailableReason import AttackerUnavailableReason
from src.enums.AttackPreference import AttackPreference
from src.models.champion.ChampionUser import ChampionUser
from src.services.alliance.war._matchup_success import (
    CountedFight,
    rank_matchups,
    rank_players,
    reference_fight,
    scope_fights,
    success_rate,
)
from src.services.alliance.war.WarService import AttackerAvailability
from tests.integration.endpoints.setup.game_setup import get_champion, get_game_account

NODE = 10
WOLVERINE = get_champion(name="Wolverine")


def _fight(ko_count=0, champion=WOLVERINE, node_number=NODE, season=1, day=1, **kwargs):
    return CountedFight(
        champion=champion,
        node_number=node_number,
        ko_count=ko_count,
        season_number=season,
        created_at=datetime(2026, 1, day, tzinfo=UTC),
        **kwargs,
    )


def _account(pseudo):
    return get_game_account(game_pseudo=pseudo)


def _entry(account, stars=7, rank=3, ascension=0, preference=AttackPreference.NEUTRAL, reason=None):
    cu = ChampionUser(
        game_account_id=account.id,
        champion_id=WOLVERINE.id,
        stars=stars,
        rank=rank,
        ascension=ascension,
        attack_preference=preference,
    )
    return AttackerAvailability(account, cu, False, reason)


def _pseudos(entries, fought=frozenset()):
    return [e.game_account.game_pseudo for e in rank_players(entries, set(fought))]


@pytest.mark.parametrize(
    ("ko_counts", "expected"),
    [
        ([1, 1, 0], 100 / 3),
        ([3, 0], 25),
        ([1], 0),
        ([0, 0], 100),
        # 29 % is where a naive `d / total * 100` lands just under the integer.
        ([0] * 29 + [1] * 71, 29),
    ],
)
def test_success_rate(ko_counts, expected):
    assert success_rate(ko_counts) == expected


class TestScopeFights:
    HERE = _fight()
    ELSEWHERE = _fight(node_number=11)

    @pytest.mark.parametrize(
        ("fights", "requested", "expected"),
        [
            ([HERE, ELSEWHERE], False, ([HERE], False, False)),
            ([HERE, ELSEWHERE], True, ([HERE, ELSEWHERE], True, False)),
            ([ELSEWHERE], False, ([ELSEWHERE], True, True)),
            ([ELSEWHERE], True, ([ELSEWHERE], True, False)),
        ],
    )
    def test_scope(self, fights, requested, expected):
        scope = scope_fights(fights, NODE, requested)
        assert (scope.fights, scope.all_nodes, scope.is_fallback) == expected


class TestRankMatchups:
    def test_order_is_rate_then_fight_count_then_name(self):
        perfect_once, perfect_twice, zed, half = (
            get_champion(name=name) for name in ("Angela", "Hulk", "Zed", "Abomination")
        )
        fights = [
            _fight(1, half),
            _fight(0, half),
            _fight(0, zed),
            _fight(0, perfect_once),
            _fight(0, perfect_twice),
            _fight(0, perfect_twice),
        ]
        ranked = [m.champion.name for m in rank_matchups(fights, NODE)]
        assert ranked == ["Hulk", "Angela", "Zed", "Abomination"]

    def test_counts_seasons_and_tiers(self):
        fights = [
            _fight(2, season=3, tier=4),
            _fight(0, season=1, tier=2, node_number=11),
            _fight(0, season=3, tier=4),
            _fight(0, season=2, is_imported=True),
        ]
        [matchup] = rank_matchups(fights, NODE)
        assert matchup.fight_count == 4
        assert matchup.node_fight_count == 3
        assert matchup.ko_count == 2
        assert matchup.success_rate == 60
        assert matchup.seasons == [1, 2, 3]
        assert matchup.tiers == [2, 4]


def test_supports_count_fights_most_used_first():
    magneto, ghost, angela = (get_champion(name=name) for name in ("Magneto", "Ghost", "Angela"))
    fights = [
        _fight(synergy_carriers=[ghost, magneto], prefights=[magneto]),
        _fight(1, synergy_carriers=[magneto]),
        _fight(synergy_carriers=[angela]),
        _fight(is_imported=True),
    ]
    [matchup] = rank_matchups(fights, NODE)
    assert [(u.champion.name, u.fight_count) for u in matchup.synergy_carriers] == [
        ("Magneto", 2),
        ("Angela", 1),
        ("Ghost", 1),
    ]
    assert [(u.champion.name, u.fight_count) for u in matchup.prefights] == [("Magneto", 1)]


class TestReferenceFight:
    def test_latest_deathless_beats_a_later_ko(self):
        latest = _fight(0, day=2)
        assert reference_fight([_fight(0, day=1), latest, _fight(1, day=3)]) is latest

    def test_latest_fight_without_a_deathless(self):
        latest = _fight(3, day=2)
        assert reference_fight([latest, _fight(1, day=1)]) is latest

    def test_season_beats_creation_date(self):
        played = _fight(0, season=5, day=1)
        old_import = _fight(0, season=2, day=20, is_imported=True)
        assert reference_fight([old_import, played]) is played


class TestRankPlayers:
    def test_each_criterion_outranks_the_next(self):
        unavailable, detested, weak, strong, preferred, fought = (
            _account(p) for p in ("unavailable", "detested", "weak", "strong", "zoe", "fought")
        )
        alphabetical = _account("Bob")
        entries = [
            _entry(unavailable, rank=6, reason=AttackerUnavailableReason.LANE),
            _entry(detested, rank=6, preference=AttackPreference.DETESTED),
            _entry(weak, rank=2, preference=AttackPreference.PREFERRED),
            _entry(strong, rank=4),
            _entry(alphabetical, rank=4),
            _entry(preferred, rank=4, preference=AttackPreference.PREFERRED),
            _entry(fought, rank=1),
        ]
        order = _pseudos(entries, {fought.id, detested.id, unavailable.id})
        assert order == ["fought", "zoe", "Bob", "strong", "weak", "detested", "unavailable"]

    def test_copy_strength_is_stars_then_rank_plus_half_ascension(self):
        entries = [
            _entry(_account("6r6a4"), stars=6, rank=6, ascension=4),
            _entry(_account("7r1"), rank=1),
            _entry(_account("7r5"), rank=5),
            _entry(_account("7r6"), rank=6),
            _entry(_account("7r5a1"), rank=5, ascension=1),
            _entry(_account("7r5a3"), rank=5, ascension=3),
        ]
        assert _pseudos(entries) == ["7r5a3", "7r6", "7r5a1", "7r5", "7r1", "6r6a4"]

    def test_one_entry_per_player_with_the_best_available_copy(self):
        account = _account("Paul")
        best_free = _entry(account, rank=4)
        entries = [
            _entry(account, rank=2),
            _entry(account, rank=6, reason=AttackerUnavailableReason.ON_DEFENSE),
            best_free,
        ]
        assert rank_players(entries, set()) == [best_free]

    def test_best_copy_when_none_is_available(self):
        account = _account("Paul")
        reason = AttackerUnavailableReason.BANNED
        best = _entry(account, rank=5, reason=reason)
        assert rank_players([_entry(account, rank=2, reason=reason), best], set()) == [best]
