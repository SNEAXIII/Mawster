# Lignes de placement des attaques (saison régulière)

**Objectif** : un joueur ne peut plus attaquer, ni préfight, hors des lignes imposées par le jeu. Les erreurs de placement disparaissent par construction, pas par drapeau a posteriori (`is_planning_error`).

**Périmètre** : les attaques (`WarService.assign_attacker`) et les préfights (`WarService.add_prefight_attacker`). Un combat est fait par une seule personne. La défense (plan de défense) n'est pas concernée.

## Lignes (régulier, 50 nœuds)

| Palier | Ligne | Nœuds |
| --- | --- | --- |
| Tier 1 | k (1 à 9) | k et k+9 : ligne 1 = {1, 10}, ligne 2 = {2, 11}, … ligne 9 = {9, 18} |
| Tier 2 | k (1 à 9) | k+18 et k+27 : ligne 5 = {23, 32}, ligne 9 = {27, 36} |
| Mini boss | lot (3) | {37,38,39}, {40,41,42}, {43,44,45} |
| Boss | motif | {46, 48, 50} ou {47, 49, 50} |

## Règle (par joueur, par guerre, par battlegroup)

- **Tier 1** : ses nœuds d'attaque et de préfight tiennent sur **une seule** ligne parmi les neuf.
- **Tier 2** : idem, **une seule** ligne parmi les neuf, indépendante du tier 1.
- **Mini boss** : au plus un nœud par lot de trois.
- **Boss** : ses nœuds tiennent dans l'un des deux motifs *(à confirmer : motif exact ou sous-ensemble ?)*.

**Plafonds (par joueur)** : 3 champions distincts dans l'équipe (`max_attackers_per_member`, déjà en code), 10 combats au total. Le code ne plafonne pas les combats aujourd'hui. La règle de lignes donne au maximum 2 + 2 + 3 + 3 = 10 nœuds, cohérent avec le plafond.

Exemple : un joueur sur la ligne 1 du tier 1 ne peut pas attaquer ni préfighter sur la ligne 2 du tier 1. Il peut en revanche combiner la ligne 1 du tier 1 avec la ligne 9 du tier 2.

Format `big_thing` : règle non applicable (10 nœuds, pas de paliers).

## Décisions ouvertes

- **Boss** : un joueur doit-il occuper *exactement* un motif, ou un sous-ensemble ?
- **Guerres déjà saisies non conformes** : signaler, passer en flag, ou laisser tel quel ?

## Points d'entrée (back)

- `assign_attacker` : valider le nouvel attaquant contre les nœuds déjà tenus par son joueur (`_taken_attackers` fournit déjà les nœuds par compte).
- `add_prefight_attacker` : même validation, sur le nœud cible et le compte fournisseur.
- `get_available_attackers` / `get_available_prefight_attackers` : filtrer les joueurs incompatibles avec le nœud demandé (le paramètre `node_number` existe déjà).

## Points d'entrée (front)

- `front/app/game/war/_components/war-attacker-selector.tsx` et `prefight-selector.tsx` : n'afficher que les joueurs renvoyés par le serveur.
- `node-slot.tsx` / `war-content.tsx` : griser les nœuds hors lignes du joueur choisi.

## Options

**Back (autorité)** : constante des lignes dans `WarFormatConfig` (régulier seulement). Un helper `assert_lane_compatible` appelé par `assign_attacker` et `add_prefight_attacker`, qui refuse (409) un nœud hors lignes du joueur.

**Front (miroir)** : sélecteurs et grille reprennent le même calcul via les listes renvoyées par le serveur.

**Recommandation** : back comme autorité, front qui reflète le même calcul. Aucune migration : la ligne se dérive du numéro de nœud.

## Sources

- Règle et numérotation : déclarées par l'utilisateur, schéma de la carte fourni en image.
- Code : `api/src/services/alliance/war/WarService.py` (`assign_attacker` l.1033, `add_prefight_attacker` l.1413, `_taken_attackers` l.740, `_assert_can_attack` l.818), `api/src/services/alliance/war/WarFormatConfig.py`.
