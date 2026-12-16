# ─── War error messages ───────────────────────────────────
BANNED_CHAMPION_LIST_DUPLICATES = "Banned champion list contains duplicates"
BANNED_CHAMPION_LIST_TOO_LONG = "Banned champion list cannot exceed 6 champions"
ACTIVE_WAR_ALREADY_EXISTS = "An active war already exists for this alliance"
NO_ACTIVE_WAR_FOR_ALLIANCE = "No active war for this alliance"
WAR_NOT_FOUND = "War not found"
CHAMPION_NOT_FOUND = "Champion not found"
CHAMPION_USER_NOT_FOUND = "Champion user not found"
TARGET_CHAMPION_USER_NOT_FOUND = "Target champion user not found"
NO_DEFENDER_ON_NODE = "No defender on this node"
NODE_HAS_NO_DEFENDER_PLACE_FIRST = "This node has no defender — place a defender first"
CHAMPION_NOT_IN_ALLIANCE_BG = (
    "This champion does not belong to a member of this alliance battlegroup"
)
CHAMPION_BANNED_FOR_WAR = "This champion is banned for this war"
CHAMPION_ALREADY_IN_ALLIANCE_DEFENSE = "This champion is already placed in the alliance defense"
NO_ATTACKER_ASSIGNED_ON_NODE = "No attacker assigned to this node"
KO_COUNT_NO_ATTACKER_ASSIGNED = "Cannot update KO count: no attacker assigned to this node"
KO_COUNT_NO_ASSIST_ASSIGNED = "Cannot update assist KO count: no assistor on this node"
BOOSTS_NO_ATTACKER_ASSIGNED = "Cannot set boosts: no attacker assigned to this node"
ONLY_OWN_CHAMPIONS_SYNERGY = "You can only add your own champions as synergy providers"
TARGET_NOT_ASSIGNED_AS_NODE_ATTACKER = (
    "Target champion is not assigned as a node attacker in this war+BG"
)
SYNERGY_PROVIDER_CANNOT_BE_TARGET = (
    "Synergy provider cannot be the same champion as the target attacker"
)
CHAMPION_ALREADY_SYNERGY_PROVIDER = "This champion is already a synergy provider in this war+BG"
SYNERGY_ATTACKER_NOT_FOUND = "Synergy attacker not found"
CHAMPION_NO_PREFIGHT_ABILITY = "This champion does not have a pre-fight ability"
TARGET_NODE_NO_DEFENDER_IN_WAR_BG = "Target node has no defender placed in this war+BG"
TARGET_NODE_NO_ATTACKER_ASSIGNED = "Target node has no attacker assigned"
CHAMPION_ALREADY_PREFIGHT_ON_NODE = "This champion is already assigned as pre-fight on this node"
PREFIGHT_ENTRY_NOT_FOUND = "Pre-fight entry not found"
COMBAT_COMPLETED_LOCKED = "Combat is locked — mark it as not done first to modify it"
FIGHT_NOT_DONE_CONFLICT = (
    "Cannot mark as planning error: fight is already marked as not done — untoggle it first"
)
FIGHT_NOT_DONE_BLOCKS_COMPLETION = (
    "Cannot mark as completed: fight is marked as not done — untoggle it first"
)
PLANNING_ERROR_CONFLICT = (
    "Cannot mark as fight not done: fight is already marked as planning error — untoggle it first"
)
NO_ATTACKER_ASSIGNED_FOR_FLAG = "Cannot flag this node: no attacker assigned"
ASSIST_NO_ATTACKER_ASSIGNED = "Cannot assign assist: no attacker assigned to this node"
ASSIST_SAME_ACCOUNT = "Assistor must be a different player than the attacker"
ASSIST_NOT_FOUND = "No assist assigned to this node"
WAR_CLOSED = "This war is closed — its opponent, bans and result can no longer change"
WAR_MAP_SEALED = "This war's season is over — its map can no longer be corrected"
ATTACKER_LEFT_BATTLEGROUP_LOCKED = (
    "This fight belongs to a player no longer in this battlegroup — it cannot be changed"
)
CHAMPION_HAS_RECORDED_COPY = "This player has a recorded copy of this champion available — use it"
PROVIDER_EXACTLY_ONE = "Give exactly one of champion_user_id or champion_id"
UNRECORDED_PREFIGHT_NEEDS_ACCOUNT = "An unrecorded pre-fight needs the game_account_id of its owner"


def champion_with_id_not_found(champion_id) -> str:
    return f"Champion {champion_id} not found"


def member_max_attackers_reached(max_attackers: int) -> str:  # pragma: no cover
    return f"This member already has {max_attackers} attackers assigned in this battlegroup"


def member_max_fights_reached(max_fights: int) -> str:
    return f"This member already has {max_fights} fights assigned in this battlegroup"


def node_outside_member_lanes(node_number: int) -> str:
    return f"Node {node_number} is outside the lanes this member already uses in this battlegroup"


def node_exceeds_map(max_node: int) -> str:  # pragma: no cover
    return f"Node number must be between 1 and {max_node} for the current format"


def ko_count_exceeds_format(max_ko: int) -> str:
    return f"KO count must be between 0 and {max_ko} for the current format"


def ko_total_exceeds_format(max_ko: int) -> str:
    return f"Attacker and assistor KOs together cannot exceed {max_ko}"
