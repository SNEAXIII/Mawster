import { setupKnowledgeBaseFast, setupKnowledgeBase } from '../../support/e2e';

describe('Knowledge Base', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('filters by player name — exact, partial lowercase, no match, clear', () => {
    const prefix = 'kb-fp';
    setupKnowledgeBaseFast(prefix).then(({ userData }) => {
      cy.apiLogin(userData.user_id, 'knowledge-base');

      const pseudo = `${prefix}Own`.slice(0, 16);

      cy.getByCy('filter-player').should('be.visible').clear();
      cy.getByCy('filter-player').type(pseudo);
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);
      cy.getByCy('fight-records-table')
        .find('tbody tr')
        .each(($tr) => cy.wrap($tr).find('[data-cy="fight-record-player"]').should('have.text', pseudo));

      const partial = pseudo.toLowerCase().slice(0, 4);
      cy.getByCy('filter-player').should('be.visible').clear();
      cy.getByCy('filter-player').type(partial);
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);

      cy.getByCy('filter-player').should('be.visible').clear();
      cy.getByCy('filter-player').type('zzznomatch');
      cy.getByCy('fight-records-table').should('contain.text', 'No fight records found.');

      cy.getByCy('filter-clear').click();
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);
    });
  });

  it('filters by attacker champion — Captain America is attacker on node 2', () => {
    setupKnowledgeBaseFast('kb-fatk').then(({ userData }) => {
      cy.apiLogin(userData.user_id, 'knowledge-base');

      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);

      cy.getByCy('filter-attacker').click();
      cy.get('[role="dialog"]').should('be.visible');
      cy.get('[role="dialog"]').find('input').type('Captain America');
      cy.contains('[role="option"]', 'Captain America').should('be.visible').click();
      cy.intercept('GET', '**/fight-records**');
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 1);

      cy.getByCy('filter-clear').click();
      cy.intercept('GET', '**/fight-records**');
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);
    });
  });

  it('filters by defender champion — Iron Man is defender on node 2', () => {
    setupKnowledgeBaseFast('kb-fdef').then(({ userData }) => {
      cy.apiLogin(userData.user_id, 'knowledge-base');

      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);

      cy.getByCy('filter-defender').click();
      cy.get('[role="dialog"]').should('be.visible');
      cy.get('[role="dialog"]').find('input').clear();
      cy.get('[role="dialog"]').find('input').type('Iron Man');
      cy.contains('[role="option"]', 'Iron Man').should('be.visible').click();
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 1);

      cy.getByCy('filter-clear').click();
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);
    });
  });

  it('filters by node number', () => {
    setupKnowledgeBaseFast('kb-fnode').then(({ userData }) => {
      cy.apiLogin(userData.user_id, 'knowledge-base');

      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);

      cy.getByCy('filter-node').should('be.visible').clear();
      cy.getByCy('filter-node').type('1');
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 1);

      cy.getByCy('filter-clear').click();
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);
    });
  });

  it('combines player and node filters', () => {
    const prefix = 'kb-fcomb';
    // setupKnowledgeBase places attackers deterministically on nodes 1 and 10,
    // avoiding the substring-match flakiness of the bulk endpoint
    setupKnowledgeBase(prefix).then(({ userData }) => {
      cy.apiLogin(userData.user_id, 'knowledge-base');

      const attackerPseudo = `${prefix}Atk`.slice(0, 16);
      cy.getByCy('filter-player').should('be.visible').clear();
      cy.getByCy('filter-player').type(attackerPseudo);
      cy.intercept('GET', '**/fight-records**');
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);

      cy.getByCy('filter-node').should('be.visible').clear();
      cy.getByCy('filter-node').type('1');
      cy.intercept('GET', '**/fight-records**');
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 1);

      cy.getByCy('filter-node').should('be.visible').should('have.value', '1');
      cy.getByCy('filter-node').clear();
      cy.getByCy('filter-node').type('50');
      cy.intercept('GET', '**/fight-records**');
      cy.getByCy('fight-records-table').should('contain.text', 'No fight records found.');

      cy.getByCy('filter-clear').click();
      cy.intercept('GET', '**/fight-records**');
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length', 2);
    });
  });

  it('shows empty state and resets with clear when filter matches nothing', () => {
    setupKnowledgeBaseFast('kb-fempty').then(({ userData }) => {
      cy.apiLogin(userData.user_id, 'knowledge-base');

      cy.getByCy('filter-node').should('be.visible').clear();
      cy.getByCy('filter-node').type('50');
      cy.getByCy('fight-records-table').should('contain.text', 'No fight records found.');
      cy.getByCy('pagination-reset').should('not.be.disabled');

      cy.getByCy('filter-clear').click();
      cy.getByCy('fight-records-table').find('tbody tr').should('have.length.greaterThan', 0);
    });
  });

  it('defaults the source filter to all sources and restores it on clear', () => {
    setupKnowledgeBaseFast('kb-fsrc').then(({ userData }) => {
      cy.apiLogin(userData.user_id, 'knowledge-base');

      cy.getByCy('filter-source-trigger').should('contain.text', 'All sources');
      cy.url().should('not.include', 'source=');

      cy.getByCy('filter-source-trigger').click();
      cy.getByCy('filter-source-non-imported').click();
      cy.getByCy('filter-source-trigger').should('contain.text', 'Non-imported');
      cy.url().should('include', 'source=non_imported');
      cy.getByCy('filter-planning-error').click();

      cy.getByCy('filter-clear').click();
      cy.getByCy('filter-source-trigger').should('contain.text', 'All sources');
      cy.url().should('not.include', 'source=');
    });
  });
});
