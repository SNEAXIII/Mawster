import { putPlanNode, setupClosedWar } from '../../support/e2e';
import {
  expectRate,
  expectSuggested,
  openSuggestions,
  setupSuggestions,
  suggestedCard,
  suggestedPlayer,
} from './attacker-suggestions-helpers';

/** Pseudos built by setupAttackerScenario. */
const ownerPseudo = (prefix: string) => `${prefix}Owner`.slice(0, 16);
const memberPseudo = (prefix: string) => `${prefix}Member`.slice(0, 16);

describe('War – Suggested attackers availability', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('assigns the suggested Player to the node', () => {
    const prefix = 'sga-pick';
    setupSuggestions(prefix, [{ attacker: 'Wolverine', kos: [0] }]).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      suggestedPlayer('Wolverine', memberPseudo(prefix)).click();
      cy.getByCy('war-attacker-search').should('not.exist');
      // Only a Player with an attack gets a group, so this tells who was assigned.
      cy.getByCy(`attacker-member-${memberPseudo(prefix)}`).should('exist');
      cy.getByCy('attacker-entry-node-10').scrollIntoView().should('be.visible');
    });
  });

  it('greys out a banned champion', () => {
    const prefix = 'sga-ban';
    setupSuggestions(prefix, [{ attacker: 'Wolverine', kos: [0] }]).then(
      ({ ownerData, allianceId, warId, championIds }) => {
        cy.apiRequest(ownerData.access_token, 'PATCH', `/alliances/${allianceId}/wars/${warId}`, {
          opponent_name: 'AttackerEnemy',
          banned_champion_ids: [championIds['Wolverine']],
        });
        openSuggestions(ownerData.user_id);

        suggestedCard('Wolverine').should('have.attr', 'data-available', 'false');
        suggestedPlayer('Wolverine', memberPseudo(prefix)).should('be.disabled').and('contain.text', 'Banned');
      },
    );
  });

  it('greys out a champion of the Active Plan', () => {
    const prefix = 'sga-def';
    // A plan is only activated once every Player of the Battlegroup holds their 5 defenders.
    const memberDefense = ['Beast', 'Colossus', 'Cyclops', 'Gambit'];
    const ownerDefense = ['Archangel', 'Havok', 'Magik', 'Nightcrawler', 'Storm'];
    const roster = (names: string[]) => names.map((name) => ({ champion: name, rarity: '7r3' }));
    setupSuggestions(prefix, [{ attacker: 'Wolverine', kos: [0] }], {
      champions: [...memberDefense, ...ownerDefense],
      memberRoster: roster(memberDefense),
      ownerRoster: roster(ownerDefense),
    }).then(({ ownerData, allianceId, memberChampionUserIds, ownerChampionUserIds }) => {
      const token = ownerData.access_token;
      cy.apiCreatePlan(token, allianceId, 1, 'Plan 1').then((plan) => {
        [...Object.values(memberChampionUserIds), ...Object.values(ownerChampionUserIds)].forEach((id, i) =>
          putPlanNode(token, allianceId, plan.id, i + 1, id),
        );
        cy.apiActivatePlan(token, allianceId, plan.id);
      });
      openSuggestions(ownerData.user_id);

      suggestedCard('Wolverine').should('have.attr', 'data-available', 'false');
      suggestedPlayer('Wolverine', memberPseudo(prefix)).should('be.disabled').and('contain.text', 'On defense');
    });
  });

  it("counts another Battlegroup's fights without proposing its Players", () => {
    const prefix = 'sga-bg';
    setupClosedWar(prefix).then(({ ownerData, ownerAccId, memberAccId, allianceId, championId }) => {
      const token = ownerData.access_token;
      // The member who fought leaves for Battlegroup 2; the owner stays with the same champion.
      cy.apiSetMemberGroup(token, allianceId, memberAccId, 2);
      cy.apiAddChampionToRoster(token, ownerAccId, championId, '7r5');
      cy.apiCreateWar(token, allianceId, 'NextEnemy').then((war) => {
        cy.apiPlaceWarDefender(token, allianceId, war.id, 1, 1, championId, 7, 3, 0);
      });
      openSuggestions(ownerData.user_id, 1);

      expectRate('Iron Man', '100 %');
      suggestedCard('Iron Man').should('contain.text', '7r3 vs 7r3');
      suggestedPlayer('Iron Man', `${prefix}Own`).should('be.enabled').and('contain.text', '7r5');
      suggestedPlayer('Iron Man', `${prefix}Mem`).should('not.exist');
    });
  });

  it('greys out a champion nobody owns', () => {
    setupSuggestions('sga-own', [{ attacker: 'Storm', kos: [0] }], { champions: ['Storm'] }).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      suggestedCard('Storm').should('have.attr', 'data-available', 'false');
      suggestedCard('Storm').find('[data-cy^="suggested-player-"]').should('not.exist');
    });
  });

  it('lists a Detested Attacker after the other Players', () => {
    const prefix = 'sga-det';
    setupSuggestions(prefix, [{ attacker: 'Wolverine', kos: [0] }], {
      // Higher rank than the member's 7r3, yet last
      ownerRoster: [{ champion: 'Wolverine', rarity: '7r5', attack_preference: 'detested' }],
    }).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      suggestedCard('Wolverine')
        .find('[data-cy^="suggested-player-"]')
        .should(($players) => {
          expect([...$players].map((el) => el.dataset.cy)).to.deep.equal([
            `suggested-player-${memberPseudo(prefix)}`,
            `suggested-player-${ownerPseudo(prefix)}`,
          ]);
        });
    });
  });

  it('gives no slot of the first view to a greyed champion', () => {
    const owned = ['Beast', 'Colossus', 'Cyclops', 'Gambit', 'Magik', 'Storm'];
    setupSuggestions(
      'sga-slot',
      // Archangel is owned by nobody, and its name ranks it first
      ['Archangel', ...owned].map((attacker) => ({ attacker, kos: [0] })),
      {
        champions: ['Archangel', ...owned],
        memberRoster: owned.map((name) => ({ champion: name, rarity: '7r3' })),
      },
    ).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      expectSuggested('Archangel', ...owned.slice(0, 5));
      cy.getByCy('suggested-show-more').should('be.visible');
    });
  });
});
