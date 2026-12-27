import { openWarNode, setupAttackerScenario } from '../../support/e2e';
import {
  expectRate,
  expectSuggested,
  NODE,
  openSuggestions,
  setupSuggestions,
  suggestedCard,
} from './attacker-suggestions-helpers';

describe('War – Suggested attackers', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('orders champions by success rate and counts every KO', () => {
    setupSuggestions(
      'sug-order',
      [
        // 1 deathless against 3 KOs → 25 %
        { attacker: 'Storm', kos: [3, 0] },
        // 3 deathless against 1 KO → 75 %
        { attacker: 'Magik', kos: [0, 1, 0, 0] },
        { attacker: 'Wolverine', kos: [0] },
      ],
      { champions: ['Storm', 'Magik'] },
    ).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      // Storm is under 70 %
      expectSuggested('Wolverine', 'Magik');
      cy.getByCy('suggested-show-more').click();
      expectSuggested('Wolverine', 'Magik', 'Storm');

      expectRate('Wolverine', '100 %');
      expectRate('Magik', '75 %');
      expectRate('Storm', '25 %');
      suggestedCard('Magik').should('contain.text', '1 KO / 4 fights').and('contain.text', 'S1-4');
      suggestedCard('Storm').should('contain.text', '3 KO / 2 fights');
    });
  });

  it('shows five available champions first, and the others on demand', () => {
    const names = ['Beast', 'Colossus', 'Cyclops', 'Gambit', 'Magik', 'Storm'];
    setupSuggestions(
      'sug-limit',
      names.map((attacker) => ({ attacker, kos: [0] })),
      { champions: names, memberRoster: names.map((name) => ({ champion: name, rarity: '7r3' })) },
    ).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      // Equal rates and fight counts fall back to the name
      expectSuggested(...names.slice(0, 5));
      cy.getByCy('suggested-show-more').click();
      expectSuggested(...names);
      cy.getByCy('suggested-show-more').should('not.exist');
    });
  });

  it('adds the fights of other nodes with the toggle', () => {
    setupSuggestions(
      'sug-toggle',
      [
        { attacker: 'Wolverine', kos: [0] },
        { attacker: 'Wolverine', node: 20, kos: [0, 0, 1] },
        { attacker: 'Storm', node: 20, kos: [0] },
      ],
      { champions: ['Storm'] },
    ).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      expectSuggested('Wolverine');
      expectRate('Wolverine', '100 %');

      cy.getByCy('suggested-toggle-all-nodes').click();
      expectSuggested('Storm', 'Wolverine');
      expectRate('Wolverine', '75 %');
      suggestedCard('Wolverine').should('contain.text', '1 on this node');

      cy.getByCy('suggested-toggle-all-nodes').click();
      expectSuggested('Wolverine');
      expectRate('Wolverine', '100 %');
    });
  });

  it('falls back to other nodes, and says so, when this one has no fight', () => {
    setupSuggestions('sug-fallback', [{ attacker: 'Wolverine', node: 20, kos: [0] }]).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      cy.getByCy('suggested-fallback').should('be.visible');
      cy.getByCy('suggested-toggle-all-nodes').should('not.exist');
      expectSuggested('Wolverine');
    });
  });

  it('opens the fights of one matchup, then returns to the selector', () => {
    setupSuggestions(
      'sug-fights',
      [
        { attacker: 'Wolverine', kos: [0, 1] },
        { attacker: 'Wolverine', node: 20, kos: [0] },
        { attacker: 'Wolverine', defender: 'Storm', kos: [0] },
        { attacker: 'Storm', kos: [0] },
      ],
      { champions: ['Storm'] },
    ).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      // 1 deathless against 1 KO → 50 %, under the first view's threshold
      cy.getByCy('suggested-show-more').click();
      cy.getByCy('suggested-fights-Wolverine').click();

      cy.getByCy('matchup-fights-dialog').within(() => {
        cy.getByCy('fight-record-node').should(($nodes) => {
          expect([...$nodes].map((el) => el.textContent)).to.deep.equal([`${NODE}`, `${NODE}`]);
        });
        cy.getByCy('fight-record-attacker').each(($el) => cy.wrap($el).should('contain.text', 'Wolverine'));
        cy.getByCy('fight-record-defender').each(($el) => cy.wrap($el).should('contain.text', 'Iron Man'));
      });

      cy.get('body').type('{esc}');
      cy.getByCy('matchup-fights-dialog').should('not.exist');
      cy.getByCy('war-attacker-search').should('be.visible');
      suggestedCard('Wolverine').should('exist');
    });
  });

  it('shows the synergies and pre-fights the past fights had', () => {
    setupAttackerScenario('sug-supp', {
      champions: [
        { name: 'Storm', champion_class: 'Mutant' },
        { name: 'Magneto', champion_class: 'Mutant', has_prefight: true },
      ],
      memberRoster: [
        { champion: 'Storm', rarity: '7r3' },
        { champion: 'Magneto', rarity: '7r3' },
      ],
    }).then(({ adminToken, ownerData, allianceId, warId, championIds, memberChampionUserIds: copies }) => {
      const token = ownerData.access_token;
      const declareWar = (opponent: string) =>
        cy.apiCreateWar(token, allianceId, opponent).then((war) => {
          cy.apiPlaceWarDefender(token, allianceId, war.id, 1, NODE, championIds['Iron Man'], 7, 3);
          return cy.wrap(war.id as string, { log: false });
        });

      // A War takes its Season when declared: the scenario's own one is off-season.
      cy.apiEndWar(token, allianceId, warId);
      cy.apiCreateOpenSeason(adminToken, 1);
      declareWar('PastEnemy').then((pastWarId) => {
        cy.apiAssignWarAttacker(token, allianceId, pastWarId, 1, NODE, copies['Wolverine']);
        cy.apiAddWarSynergy(token, allianceId, pastWarId, 1, copies['Storm'], copies['Wolverine']);
        cy.apiAddWarPrefight(token, allianceId, pastWarId, 1, copies['Magneto'], NODE);
        cy.apiEndWar(token, allianceId, pastWarId);
      });
      declareWar('NextEnemy');
      openSuggestions(ownerData.user_id);

      expectSuggested('Wolverine');
      cy.getByCy('suggested-synergies-Wolverine').should('contain.text', 'Storm ×1');
      cy.getByCy('suggested-prefights-Wolverine').should('contain.text', 'Magneto ×1');
    });
  });

  it('shows the rate in the normal list, for tested champions only', () => {
    setupSuggestions('sug-list', [{ attacker: 'Wolverine', kos: [0] }], {
      champions: ['Storm'],
      memberRoster: [{ champion: 'Storm', rarity: '7r3' }],
    }).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      cy.getByCy('attacker-card-Wolverine').find('[data-cy="attacker-rate-Wolverine"]').should('have.text', '100 %');
      cy.getByCy('attacker-card-Storm').should('exist');
      cy.getByCy('attacker-rate-Storm').should('not.exist');
    });
  });

  it('keeps the suggestions matching the champion search', () => {
    setupSuggestions(
      'sug-search',
      [
        { attacker: 'Wolverine', kos: [0] },
        { attacker: 'Storm', kos: [1] },
      ],
      { champions: ['Storm'] },
    ).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);
      expectSuggested('Wolverine');

      // 0 %, so out of the first view: a search shows it all the same
      cy.getByCy('war-attacker-search-champion').type('sto');
      expectSuggested('Storm');

      cy.getByCy('war-attacker-search-champion').clear().type('zzz');
      cy.getByCy('suggested-attackers').should('not.exist');

      cy.getByCy('war-attacker-search-champion').clear();
      expectSuggested('Wolverine');
    });
  });

  it('says so when no past fight counts', () => {
    setupSuggestions('sug-none', []).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);

      cy.getByCy('suggested-empty').should('be.visible');
      cy.getByCy('suggested-attackers').should('not.exist');
      cy.getByCy('attacker-card-Wolverine').should('be.visible');
    });
  });

  it('starts unfolded, and stays folded once folded', () => {
    setupSuggestions('sug-fold', [{ attacker: 'Wolverine', kos: [0] }]).then(({ ownerData }) => {
      openSuggestions(ownerData.user_id);
      expectSuggested('Wolverine');

      cy.getByCy('suggested-fold').click();
      suggestedCard('Wolverine').should('not.exist');
      cy.getByCy('suggested-toggle-all-nodes').should('not.exist');

      cy.get('body').type('{esc}');
      cy.getByCy('war-attacker-search').should('not.exist');
      openWarNode(NODE);
      cy.getByCy('suggested-fold').should('have.attr', 'aria-expanded', 'false');
      suggestedCard('Wolverine').should('not.exist');

      cy.getByCy('suggested-fold').click();
      expectSuggested('Wolverine');
    });
  });
});
