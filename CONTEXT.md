# Mawster

Alliance management tool for Marvel Contest of Champions (MCOC): rosters, alliance
war planning, and the vision pipeline that reads a player's roster from screenshots.

## Language

### Identity

**Account**:
A person's login on Mawster, held via Discord or Google OAuth. Carries the platform
role and is the subject of moderation (mute, warn). Has no in-game meaning.
_Table_: `user`.
_Avoid_: user (in game-domain prose), profile.

**Login event**:
One moment an Account obtained a fresh backend token: an OAuth sign-in or a token refresh.
Counted per Account, never per Player.
_Table_: `login_log`.
_Avoid_: connexion, session, visit.

**Feedback**:
What an Account wrote about Mawster itself, addressed to the Admins. Belongs to the Account,
never to a Player: it judges the app, not the game. Shown as "Avis" in the interface.
_Avoid_: comment, review, note (taken by Fight Note).

**Feedback Prompt**:
Mawster asking an Account for Feedback at a set moment: once a Season it took part in has
ended — at least one of its Players holds a Fight Record in that Season — or once on arrival:
in the Account's first week once one of its Players is in an Alliance, in its second week if
none is yet. Ignored, it asks again; Season ones declined three Seasons running never ask again.
_Avoid_: survey, popup (in prose), notification.

**Player**:
One in-game MCOC identity bound to an Account. Everything in the game domain —
alliance membership, roster, war actions, authorship — refers to a Player, never to
an Account. An Account may bind up to 10 Players (an arbitrary anti-abuse cap).
_Table_: `game_account`.
_Avoid_: user, member, account.

Moderation is deliberately coarser than the game domain: muting an Account silences
every Player bound to it, while an officer demotion affects a single Player.

**Alliance**:
A group of up to 30 Players — three Battlegroups of ten — owned by one Player and
administered by Officers.

**Outdated Alliance**:
An Alliance whose last ended War was opened more than three weeks ago, or that has ended
none. An admin-side activity signal only.
_Avoid_: inactive, stale, dead.

**Owner**:
The single Player an Alliance belongs to.

**Officer**:
A Player granted administration rights over an Alliance — placing defense, running
wars, inviting.

**Strategist**:
A Player granted placement rights over an Alliance, and no authority over its people:
they lay out the Defense Plans for anyone, record the enemy defenders on the
War map and flag a fight as not done or a planning error, across all three Battlegroups. They invite nobody, remove nobody, promote
nobody. Ranks between a plain member and an Officer — the two are exclusive, and an
Officer demoted falls back to plain member, never to Strategist.
_Table_: `alliance_strategist`.
_Avoid_: planner, planneur, deputy.
_Debt_: the rule granting the placement right is spelled three times —
`AllianceService.can_place`, and again inline in each of the two maps
`get_my_roles` returns. Changing who may place means changing all three, and
only the first is covered by a guard test. They cannot simply call each other:
`can_place` queries, while `get_my_roles` reads relationships already loaded in
a loop. A pure predicate over the four id sets, called by all three, is the fix.

**Visitor**:
A Player attached to an Alliance in read-only: sees everything a plain member sees,
changes nothing. Permanent, with no expiry — a read-only member, not a guest pass.

The rank only means something because an Alliance's interior — its Players, its
Officers, its Defense Plans — is closed to whoever holds no rank in it. Being
outside is the default; a Visitor is how you let someone in without letting them act.

**Alliance Listing**:
What an Alliance shows to whoever holds no rank in it: its name, tag, Elo, Tier and how
many Players it holds. Impersonal by construction — it names nobody, not even the Owner.
Everything else is the interior, and the interior is read by its own Players and its
Visitors, nobody else.
_Avoid_: public alliance, alliance summary, alliance card.

**Admin**:
An Account with a platform-wide role (admin, super admin). Moderates Accounts and
handles reported Fight Notes. Unrelated to any Alliance rank — and with no way into an
Alliance's interior at all: a reported Fight Note is the only bridge, and a Player opens
it (see `docs/adr/0006-admins-cannot-read-alliance-interiors.md`).

**Admin Audit Entry**:
One call to an admin endpoint, accepted or refused, whoever made it — an Admin, an
Account without the role, or an unknown caller. Every error is one, a successful read is not.
_Table_: `admin_audit_entry`.
_Avoid_: admin action, admin log, event.

**Battlegroup**:
One of the three squads of ten Players an Alliance splits into for war. Names both a
Player's squad membership and a coordinate on the war map. Membership is strict: a
Player acts only within their own Battlegroup and is never assigned to a node of
another.
_Avoid_: alliance group, BG (in prose), group.
_Debt_: `GameAccount.alliance_group` spells this concept a second time, untyped and
unbounded — should be renamed to `battlegroup` and given the `Battlegroup` type.

**Player Dashboard**:
The signed-in home: what one Player has to act on right now — Alliance invitations, Upgrade
Requests, their own fights in the running War, their Champions on the Active Plan. Shows one
Player at a time, picked among the Account's Players. Acts as a plain member even for an
Officer or a Strategist: planning stays on the War and Defense screens.
_Avoid_: board (taken by Tier List), user dashboard, Admin dashboard (the platform one).

### Champions

**Champion**:
A catalog entry: one of the game's characters, identical for every Player.

**Roster Entry**:
One Player's copy of a Champion, with its stars, rank, signature and ascension. Two
Players owning the same Champion have two distinct Roster Entries.
_Table_: `champion_user`.
_Avoid_: champion user, instance, owned champion.
_Debt_: the table is named `champion_user` and keyed by `game_account_id` — a
historical misnomer. Should become `roster_entry`; the rename is a real migration
across API, front and E2E, so it is deferred, not accepted.

**Ascension Request**:
An Account asking the Admins to mark a Champion as ascendable, after the game opened
ascension to it. Targets the catalog, never a Roster Entry — raising a Roster Entry's
own ascension is not a request, the Player just does it.
_Table_: `ascension_request`.
_Avoid_: ascendable request, upgrade request (that is an Officer asking a Player).

**Attack Preference**:
How eager a Player is to attack with a Roster Entry: Preferred, Neutral or Detested. Set
by its owner only; attack-side information that never touches defense.
_Avoid_: favourite, attacker flag.

**Preferred Attacker**:
A Roster Entry whose Attack Preference is Preferred — the Player wants to attack with it.
_Avoid_: favourite, main.

**Detested Attacker**:
A Roster Entry whose Attack Preference is Detested — the Player does not want to attack
with it. The opposite of a Preferred Attacker, not a judgement on its defense.
_Avoid_: banned (a War's bans are another thing), blacklisted, disliked.

### Tier lists

**Tier List**:
A ranked opinion about Champions: rows labelled and coloured, Champions dropped into them.
Spans the whole Champion catalog, never a roster — you rank Champions you will never own.
Kept in the browser, up to twenty, signed in or not: the backend holds none (see
`docs/adr/0020-tier-lists-live-in-the-browser.md`). Shared by exporting a file.
_Avoid_: board, tierlist (in prose), tier (that is one row).

**Tier**:
One row of a Tier List: a label, a colour, a position. Holds Rankings and nothing else.
_Avoid_: never the bare word in prose next to an Alliance — an Alliance's Tier is its
competitive bracket (`Tier = 1..20`), an unrelated concept. Say "Tier List row" when both
are in play.

**Ranking**:
One Champion sitting in one Tier, at a position. Scoped to its Tier List — the same
Champion is S in one and C in another, and two Tier Lists share nothing.
_Avoid_: placement (taken by Defense Placement), slot, entry.

**Tag**:
A mark the owner puts on a Champion inside one Tier List: attacker, defender, worth taking
into Alliance War, worth taking into Battlegrounds, and awakened, which carries a signature
value. A Champion carrying both attacker and defender shows as a dual threat — a derived
badge, never a tag anyone sets.

An opinion, never a fact. The defender tag means "I rate it on defense" and is unrelated to
a Saga's `is_saga_defender`, which is a Season bonus the game grants. Likewise the
Battlegrounds tag names the game's PvP mode, never Mawster's Battlegroup. Tags double as
the pool filters.
_Debt_: non-playable catalog entries (event bosses, minions — `doombot`, `symbioid`,
`sentinelbot`, `anti-venomoid`) are hidden by a hard-coded list in the front. The fact
belongs to the catalog: `Champion` should carry `is_playable`, so roster search and the
vision pipeline read the same truth.

### War

**War**:
One battle between an Alliance and an Opponent, fought across the three Battlegroups.
May belong to a Season.

Closing a War is final for what the War itself carries: its Opponent, its War Bans, its
result and the Elo it moved. The whole War is there to get those right. Its map is not
final: a Defender, an Attacker, a boost or a Synergy Carrier changed at the last
minute is a slip that still gets corrected after the close. Enemy deaths are the
lasting exception, correctable at any time on any War.

**Season**:
A numbered competitive period of 12 Wars. Sagas are scoped to a Season.

**Latest Season**:
The active Season or, between two Seasons, the last one that ended. Statistics show it,
and a closed War's map stays correctable while its Season is the Latest Season. The
next Season going live is what seals it.
_Avoid_: current season (the code's current season is the one not yet ended, upcoming
included, and sets the War format), displayed season, active season.

**Big Thing**:
A Season format that shrinks the War: every Player brings at most two attackers and
fights a single node, instead of the regular 50-node map. Rare — Seasons are normally
regular.

**Saga**:
A Season-scoped bonus attached to specific Champions. A Champion may carry an attack
saga, a defense saga, or both — the two are tracked apart so each side can be filtered
on its own.

**Opponent**:
The enemy alliance in one War, identified only by a name a Player typed. Opponents
are not Mawster users and have no Alliance row: two Wars against the same enemy are
deliberately unlinked.
_Avoid_: enemy alliance (as if it were an Alliance).

**War Ban**:
A Champion nobody may send as an Attacker in one War. Bans are offensive only — any
Champion may still be placed in defense. Two sources meet in the same list: the bans
the game imposes, which hold for a whole Season and vary by Tier, and the bans the two
alliances agreed on for that one War.
_Table_: `war_ban`.

**Elo**:
An Alliance's war rating. It moves only on Wars fought inside a Season
(`elo_change`) — off-season Wars leave it untouched.

**Tier**:
The difficulty bracket an Alliance wars in, derived from its Elo — 1 is the top, 20
the bottom and the starting point. It sets how hard the nodes hit, so two fights are
only comparable at equal Tier; that is why every War and every Fight Record carries
the Tier it was fought at.

A running War carries no Tier yet: it is stamped when the War is closed, on purpose,
so an Alliance Tier corrected late — after someone noticed it was stale mid-war — still
lands on the War and on the Elo it moves.

**Fight Record**:
A record of one fight that actually happened. Freezes only what a later upgrade would
rewrite, the Attacker's rank and ascension; everything else is read from the War Node.
Re-frozen from the new Attacker's current stats when a closed War's Attacker is
corrected, so a correction may show a fight as easier than it was, never harder.
_Table_: `war_fight_record`.
_Avoid_: fight, combat log.

**Win Streak**:
A Player's latest fights in a row without a KO, as an Attacker, across every Season —
the season filter never resets it. Only closed Wars inside a Season count. Fights run
in War date order, then by ascending node number. A KO or a fight flagged not done
breaks it; a planning error is skipped; the done flag plays no part. A KO taken as Assistor
breaks it too; an assist without a KO never extends it.
Computed on the fly, never stored.
_Avoid_: series, combo.

### War assignments

Four distinct roles, each bringing one Roster Entry into a War:

**Attacker**:
The Roster Entry that fights an enemy defender on a node.

**Prefight**:
A Roster Entry — or an Unrecorded Copy — brought only for the buff it applies before a fight. Targets a node.
_Avoid_: attacker, support.

**Synergy Carrier**:
A Roster Entry — or an Unrecorded Copy — brought only to buff another of your own Roster Entries. Targets a
champion, never a node — that is what separates it from a Prefight.
_Avoid_: synergy, support.

**Assistor**:
The Roster Entry of a second Player who fights the same War Node alongside its Attacker, and must
reach that node like a Prefight. Each side counts it as a fight of their own (half a fight in the
weighted count); their KOs share the node's KO cap.
_Avoid_: helper, second attacker.

**Unrecorded Copy**:
A copy of a Champion the Player owns but never entered on the site — typically a lower
copy of one standing on defense. Brought only as Synergy Carrier or Prefight, never as
Attacker; allowed only when no recorded copy of that Champion is off the Active Plan.
Rarity and rank unknown. Shown as *on defense*, *not in roster*, or *recorded copy free* once a
recorded copy leaves defense or gets entered — derived at read time, never re-linked.
_Avoid_: ghost, placeholder, unknown champion.

### War map

**War Node**:
One node of one War: the enemy defender an Officer recorded there, the Attacker
assigned to it, and what happened (KO count, completion).
_Table_: `war_defense_placement`.
_Avoid_: placement, war defense placement.

The enemy defender on a War Node is entered by an Officer to mirror what the game
shows. Nobody on your side placed it — `placed_by` reads "recorded by".

The regular 50-node map has four quarters: tier 1 (1-18), tier 2 (19-36), mini boss
(37-45) and boss (46-50). The defense map and the grid filters follow the quarters; the war
stats count nodes 37-49 as **Mini Bosses** and node 50 as the **Boss**.

**Ready**:
A Battlegroup whose attacks are open in one running War: a Strategist says its plan holds
well enough for the Attackers to start. Closed until someone opens it; a signal, it blocks nothing.
_Table_: `war_ready_battlegroup`.
_Avoid_: validated (that is a Defense Plan's state), light, go.

**Defense Template**:
A reusable composition of Champions on the nodes of one Season format, owned by the
Alliance and tied to no Battlegroup and no Player. Names a Champion, never a copy of it —
rarity and rank are chosen when a Player is assigned, so a Template can plan around a
Champion nobody has ranked up yet. May be partial, never holds the same Champion twice.
Up to 15 per format.
_Table_: `defense_template` (nodes: `defense_template_node`).
_Avoid_: draft, defense draft.

**Defense Plan**:
Your own Alliance's defensive layout for one Battlegroup in one Season format: which
Roster Entry sits on which node. Born as a copy of a Defense Template — an empty one for
a plan written from scratch — then independent: editing either never touches the other.
Up to 10 per Battlegroup and format. Tied to the format, never to a Season: a plan
persists across Seasons and between Wars.

A plan is **Validated** once every Champion on it has a Player, no Player exceeds the
format's defender cap, and the map is as full as the Battlegroup allows — every node
taken, or every member at their cap — and **Incomplete** otherwise. Derived from the nodes, never set by hand: a member leaving
keeps their Champions on the nodes, drops only the Player, and sends the plan back to
Incomplete on its own.
_Table_: `defense_plan` (nodes: `defense_plan_node`).
_Avoid_: defense assignment, defense placement (ambiguous with War Node), layout, draft.

**Active Plan**:
The one Defense Plan per Battlegroup and format marked in use. The Season's format picks
which Active Plan a Battlegroup shows, so a format switch leaves the other format's plans
untouched. Only a Validated plan can be activated, and activating one demotes the previous;
an Active Plan that later loses a Player stays active, flagged incomplete. A Roster Entry
is "on defense" — barred from being an Attacker — only on the Active Plan of the War's format;
every other plan is a draft of intent and blocks nothing. Plain members and Visitors see only Active Plans; every other plan and every
Template needs the placement right.
_Table_: `defense_active_plan`.

**Diversity**:
The read-only view of every catalog Champion, the ones placed on the Active Plans in colour and
the others greyed — either merged across the Alliance (which Battlegroups hold each Champion) or
for one Battlegroup (each placement's rank and ascension). Open to every member; loaded on
demand, never stored.

**Rank Threshold**:
A rarity and an ascension a viewer picks on a Defense Plan, under which its defenders show
as still to rank up, along with its Unfilled nodes — a Champion with no Player, or no
Champion at all. Ascension only counts for an ascendable Champion. Kept per viewer, never stored.
_Avoid_: rank target, rank counter.

The asymmetry is deliberate: your layout is a plan you reuse and refine, while an
enemy layout is throwaway scouting of a different Opponent every War.

### Vision

The pipeline that reads a Player's roster from game screenshots.

**Import**:
One session: the screenshots a Player sent together, read as a batch and reviewed as
a batch. A Player may have only one Import awaiting review at a time.

**Reading**:
What the AI understood of one champion on one screenshot: a name, class, stars, rank,
signature. A Reading is a guess, never a fact — its champion name is free text and
may match no Champion in the catalog. It becomes domain data only when the Player
accepts it and it turns into a Roster Entry.
_Table_: `vision_prediction`.
_Avoid_: prediction (internal), detection.

**Score**:
How sure the AI is of a Reading's champion, surfaced to the Player as
Clear / Uncertain / Ambiguous. Low score means the AI hesitated, not that it erred.
A wrong Reading is corrected by hand from the Champion catalog.
_Field_: `confidence`.

**Dataset Sample**:
A screenshot and its confirmed Readings, kept for training after the Player opted in.
Copied apart from the Import (its own object store, no foreign keys) and expired after
30 days. Consent is the Import's `share_dataset`: withdrawing it removes the samples
under that Import.
_Objects_: `dataset/samples/{import_id}/`.

`vision_job` is queue plumbing, one screenshot in flight. It is not a domain term and
never appears in player-facing wording.

### Notes

**Fight Note**:
What a Player wrote about one node in one War. Private to their Alliance.
_Table_: `war_fight_note`.

A reported Fight Note leaves that privacy: its history becomes readable by Admins, who
may sanction the Account behind the author (see Account, Player).

**Cleared Note**:
A reported Fight Note an Admin judged fine: the report was unjustified and the note
stands. Clearing approves the note, it never publishes it — a Fight Note stays private
to its Alliance.
_Avoid_: whitelisted (the column name), approved note.

### Roster upkeep

**Upgrade Request**:
An Officer asking a Player — another Officer included — to take one of their Roster
Entries up to a given rank, so it can be used in war. Marked done when the Player has
ranked it.
_Table_: `requested_upgrade`.

**Rarity**:
A Roster Entry's stars and rank taken together, written the way the game does: "7r3".
A wire and display format only — stored as the typed `stars`/`rank` pair on both sides
(`ChampionUser`, `RequestedUpgrade`), parsed and compared through `ChampionRarity`.
Ordered on the (stars, rank) pair, never on the code — a star level outranks a rank.
_Avoid_: rarity string, rank code.

### Masteries

**Mastery**:
A game-side perk a Player unlocks and spends points in. Catalog entry, identical for
every Player.

**Mastery Loadout**:
One saved allocation of a Player's mastery points. A Player keeps two in Mawster — the
one they play on attack and the one they leave up on defense — because masteries get
re-swapped between the two roles.

For each Mastery a Player records what they have **unlocked** (the ceiling they can
reach without spending resources) plus their attack and defense allocations.

### Imported history

**Imported Fight Record**:
A Fight Record that belongs to no War in Mawster, loaded from a CSV: fights from before
the app existed, or from an outside source, brought in to enrich the history.
_Table_: `war_fight_record_import`.
