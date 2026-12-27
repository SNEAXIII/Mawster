# Suggestion d'attaquants en guerre

**Objectif** : quand on choisit l'attaquant d'un node, proposer ceux qui ont déjà bien marché contre ce défenseur, d'après les guerres passées.

**Statut** : exploration terminée, rien n'est codé. Suite : `/flow:feature`.

## Décisions

| Sujet | Choix |
| --- | --- |
| Emplacement | ★ Section « Suggérés » en haut du sélecteur d'attaquant, node par node. Un plan complet du Battlegroup pourra venir ensuite. |
| Source | ★ Les Fight Records de l'alliance, imports CSV compris. Pas de données d'autres alliances. |
| Matchup | Un champion attaquant contre un champion défenseur (voir `CONTEXT.md`). |
| Même node | ★ Prioritaire : on classe d'abord les combats contre ce défenseur sur ce node. Les autres nodes n'apparaissent qu'avec un toggle, ou s'il n'existe aucun combat défenseur + node. |
| Recherche | La recherche de champion filtre aussi les suggestions, nom et alias. Toutes celles qui correspondent s'affichent, même sous 70 %. Les autres filtres n'y touchent pas. |
| Repli | La section se replie avec la flèche de son titre. Dépliée par défaut ; repliée, elle le reste d'un node à l'autre jusqu'au rechargement de la page. |
| Ratio | ★ `deathless / (KO + deathless) × 100`, un deathless étant un combat sans KO. 2 combats à 1 KO + 1 deathless = 33 %. 1 combat à 3 KO + 1 deathless = 25 %. Ce n'est pas la formule des stats. |
| Tri des champions | Du meilleur ratio au moins bon. À égalité, le plus de combats. Pas de minimum : 1 combat réussi sur 1 passe devant 29 sur 30. |
| Infos affichées | Ratio, nombre de combats, saisons et Tiers. |
| Synergies et prefights | Affichés sur la carte avec le nombre de combats comptés où ils ont servi, le plus fréquent d'abord. Ni le ratio ni le tri n'en dépendent. Inconnus pour un import CSV. |
| Détail | Pop-up avec le tableau de la knowledge base, filtré sur l'attaquant, le défenseur, le node, le format et l'alliance. Seuls les combats comptés y figurent. |
| Saisons | Toutes, mais seulement dans le même format que la guerre en cours (normale ou Big Thing). Guerres hors saison et imports sans saison ignorés. |
| Sans historique | Un champion qui n'a jamais affronté ce défenseur n'a pas de score et n'est pas suggéré. Si aucun combat ne compte contre ce défenseur, un message le dit. |
| Combats comptés | Tous sauf « non fait », erreur de planning et assisté, exclus pour l'instant avec un commentaire `ponytail` dans le code. Un combat non coché « terminé » compte. Un KO vaut un KO, sans pondération. |
| Tier et rang | Tout compte. On affiche qui a battu quoi, par exemple « 7r5a3 vs 7r5 » : le deathless le plus récent, sinon le dernier combat. « Importé » pour un import CSV. |
| Nombre affiché | 5 champions au plus, à partir de 70 %, puis « voir plus ». Le ratio s'affiche aussi sur les portraits de la liste normale. |
| Qui est proposé | Le champion d'un joueur du Battlegroup du node, encore disponible pour ce node. L'historique vient de toute l'alliance, y compris des autres Battlegroups. Un attaquant indisponible reste affiché, grisé et non cliquable, pour montrer le matchup. |
| Ordre des joueurs | Les champions sont classés d'abord, puis les joueurs qui les ont : 1. pas Detested, 2. a déjà fait ce matchup, 3. rang, 4. Preferred. |
| Valeur du rang | Les étoiles d'abord : un 6★ passe toujours après un 7★. Ensuite `rang + ascension / 2`, du plus haut au plus bas : 7r5a1 (5,5) passe devant 7r5 et derrière 7r6. |

## Affichage

```
Suggérés · Angela · node 24            [ ] Autres nodes

Iceman    92 %   1 KO / 12 combats   S65-67 · T1-3
          7r5a3 vs 7r5               [Voir les combats]
          → Paul (déjà fait) · Léa 7r5 · Tom (Detested)

                    [Voir plus]
```

Cliquer sur un joueur l'assigne au node.

## Données

- Production, stats publiques relevées le 2026-12-27 : 20 938 combats, 241 guerres, 5 alliances actives sur 30 jours, 288 joueurs. Soit environ 87 combats par guerre. Les imports CSV ne sont pas comptés dans ce total.
- La répartition par alliance n'est pas connue.
- Un import CSV n'a ni joueur, ni Tier, ni rang, et ne dit pas s'il y a eu assistance ou erreur de planning.

## Existant

- `WarService.get_available_attackers` écarte déjà les bans, les champions en défense, les lignes incompatibles, les joueurs pleins et ceux au maximum de combats, à condition de passer `node_number`.
- `attacker-order.ts` trie par préférence puis rareté, sans regarder l'historique.
- `_stat_expressions.py` définit le ratio de la maison : `(1 - KO / combats) × 100`, où un « non fait » compte 3 KO.
- `get_available_attackers` ne renvoie pas les indisponibles : il faudra les récupérer autrement pour les griser.
- `assign_attacker` revérifie tout au clic : Battlegroup, ban, défense, équipe pleine, ligne, nombre de combats.
- `GET /fight-records` a déjà les filtres de la pop-up, sauf l'exclusion des combats assistés.
- `KnowledgeBaseTable` est réutilisable.
- `useKnowledgeBaseViewModel` réécrit l'URL de la page à chaque filtre : la pop-up ne peut pas le reprendre tel quel.

## Points d'attention

- L'ADR 0003 dit que les Fight Records ne sont pas « an evidence base ». Cette phrase est à réviser quand la fonctionnalité sera construite.
- Le Matchup Builder, supprimé en novembre 2026 (#821), reposait sur des notes saisies à la main : 28 notes pour 27 alliances. Ici, aucune saisie.

## Sources

- Code : `FightRecordService.py`, `WarService.py`, `StatsService.py`, `_stat_expressions.py`, `war-attacker-selector.tsx`, `use-knowledge-base-viewmodel.ts`, `fight_record_controller.py`.
- PR #821, ADR 0003, ADR 0006.
