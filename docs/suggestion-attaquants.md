# Suggestion d'attaquants en guerre

**Objectif** : quand on choisit l'attaquant d'un node, proposer ceux qui ont déjà bien marché contre ce défenseur, d'après les guerres passées.

**Statut** : exploration en cours, rien n'est codé.

## Décisions

| Sujet | Choix |
| --- | --- |
| Emplacement | ★ Section « Suggérés » en haut du sélecteur d'attaquant, node par node. Un plan complet du Battlegroup pourra venir ensuite. |
| Source | ★ Les Fight Records de l'alliance, imports CSV compris. Pas de données d'autres alliances. |
| Matchup | Un champion attaquant contre un champion défenseur (voir `CONTEXT.md`). |
| Même node | ★ Prioritaire : on classe d'abord les combats contre ce défenseur sur ce node. Les autres nodes n'apparaissent qu'avec un toggle, ou s'il n'existe aucun combat défenseur + node. |
| Ratio | ★ `(1 - KO / combats) × 100`, la formule des stats. 2 KO en 3 combats = 33 %. 3 KO en 2 combats = -50 %. |
| Tri des champions | Du meilleur ratio au moins bon. À égalité, le plus de combats. Pas de minimum : 1 combat réussi sur 1 passe devant 29 sur 30. |
| Infos affichées | Ratio, nombre de combats, saisons et Tiers. |
| Détail | Pop-up avec le tableau de la knowledge base, filtré sur l'attaquant, le défenseur, le node, le format et l'alliance. |
| Saisons | Toutes, mais seulement dans le même format que la guerre en cours (normale ou Big Thing). |
| Sans historique | Un champion qui n'a jamais affronté ce défenseur n'a pas de score et n'est pas suggéré. |
| Combats comptés | Tous sauf « non fait », erreur de planning et assisté. Un combat non coché « terminé » compte. Un « non fait » est ignoré, sans pénalité de 3 KO. |
| Tier et rang | Tout compte. On affiche qui a battu quoi, par exemple « 7r5a3 vs 7r5 ». |
| Nombre affiché | 5 champions au plus, à partir de 70 %, puis « voir plus ». Le ratio s'affiche aussi sur les portraits de la liste normale. |
| Qui est proposé | Le champion d'un joueur précis, parmi les attaquants disponibles pour ce node. |
| Ordre des joueurs | Les champions sont classés d'abord, puis les joueurs qui les ont : 1. pas Detested, 2. a déjà fait ce matchup, 3. rang, 4. Preferred. |

## Questions ouvertes

- Les combats hors saison : leur format n'est pas enregistré.
- Les combats affichés dans la pop-up mais non comptés dans le ratio.

## Données

- Production, stats publiques relevées le 2026-12-27 : 20 938 combats, 241 guerres, 5 alliances actives sur 30 jours, 288 joueurs. Soit environ 87 combats par guerre. Les imports CSV ne sont pas comptés dans ce total.
- La répartition par alliance n'est pas connue.
- Un import CSV n'a ni joueur, ni Tier, ni rang, et ne dit pas s'il y a eu assistance ou erreur de planning.

## Existant

- `WarService.get_available_attackers` écarte déjà les bans, les champions en défense, les lignes incompatibles et les joueurs pleins.
- `attacker-order.ts` trie par préférence puis rareté, sans regarder l'historique.
- `_stat_expressions.py` définit le ratio de la maison : `(1 - KO / combats) × 100`, où un « non fait » compte 3 KO.

- `GET /fight-records` accepte déjà tous les filtres de la pop-up, et `KnowledgeBaseTable` est réutilisable.
- `useKnowledgeBaseViewModel` réécrit l'URL de la page à chaque filtre : la pop-up ne peut pas le reprendre tel quel.

## Points d'attention

- L'ADR 0003 dit que les Fight Records ne sont pas « an evidence base ». Cette phrase est à réviser quand la fonctionnalité sera construite.
- Le Matchup Builder, supprimé en novembre 2026 (#821), reposait sur des notes saisies à la main : 28 notes pour 27 alliances. Ici, aucune saisie.

## Sources

- Code : `FightRecordService.py`, `WarService.py`, `StatsService.py`, `_stat_expressions.py`, `war-attacker-selector.tsx`, `use-knowledge-base-viewmodel.ts`, `fight_record_controller.py`.
- PR #821, ADR 0003, ADR 0006.
