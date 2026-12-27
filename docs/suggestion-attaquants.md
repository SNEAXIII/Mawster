# Suggestion d'attaquants en guerre

**Objectif** : quand on choisit l'attaquant d'un node, proposer ceux qui ont déjà bien marché contre ce défenseur, d'après les guerres passées.

**Statut** : exploration en cours, rien n'est codé.

## Décisions

| Sujet | Choix |
| --- | --- |
| Emplacement | ★ Section « Suggérés » en haut du sélecteur d'attaquant, node par node. Un plan complet du Battlegroup pourra venir ensuite. |
| Source | ★ Les Fight Records de l'alliance, imports CSV compris. Pas de données d'autres alliances. |
| Matchup | Un champion attaquant contre un champion défenseur (voir `CONTEXT.md`). |
| Tri des matchups | KO du moins au plus, avec le ratio et le nombre de combats affichés. |
| Combats exclus | Erreurs de planning et combats assistés. |
| Qui est proposé | Le champion d'un joueur précis, parmi les attaquants disponibles pour ce node. |
| Ordre des joueurs | 1. pas Detested, 2. a déjà fait ce matchup, 3. rang, 4. Preferred. |

## Questions ouvertes

- Comment le tri par KO et l'ordre des joueurs se combinent.
- KO total ou KO par combat, et le nombre minimum de combats.
- Le poids du même node.
- Les combats restés `PENDING` dans une guerre close : les compter ou non.
- L'écart de Tier et de rang entre le combat passé et celui à venir.

## Données

- Production, stats publiques relevées le 2026-12-27 : 20 938 combats, 241 guerres, 5 alliances actives sur 30 jours, 288 joueurs. Soit environ 87 combats par guerre. Les imports CSV ne sont pas comptés dans ce total.
- La répartition par alliance n'est pas connue.
- Un import CSV n'a ni joueur, ni Tier, ni rang, et ne dit pas s'il y a eu assistance ou erreur de planning.

## Existant

- `WarService.get_available_attackers` écarte déjà les bans, les champions en défense, les lignes incompatibles et les joueurs pleins.
- `attacker-order.ts` trie par préférence puis rareté, sans regarder l'historique.
- `_stat_expressions.py` définit le ratio de la maison : `(1 - KO / combats) × 100`.

## Points d'attention

- L'ADR 0003 dit que les Fight Records ne sont pas « an evidence base ». Cette phrase est à réviser quand la fonctionnalité sera construite.
- Le Matchup Builder, supprimé en novembre 2026 (#821), reposait sur des notes saisies à la main : 28 notes pour 27 alliances. Ici, aucune saisie.

## Sources

- Code : `FightRecordService.py`, `WarService.py`, `StatsService.py`, `_stat_expressions.py`, `war-attacker-selector.tsx`.
- PR #821, ADR 0003, ADR 0006.
