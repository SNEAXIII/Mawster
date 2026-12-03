import { setupAdmin, setupAllianceOwner } from '../../support/e2e';

describe('Admin — knowledge base panel', () => {
  beforeEach(() => {
    cy.truncateDb();
    setupAdmin('kb-admin').then(({ user_id }) => {
      cy.apiLogin(user_id);
    });
  });

  it('knowledge base panel is visible', () => {
    cy.navTo('admin');
    cy.getByCy('tab-knowledge-base').click();
    cy.getByCy('knowledge-base-panel').should('be.visible');
  });

  it('click refresh wars button → result message visible', () => {
    cy.navTo('admin');
    cy.getByCy('tab-knowledge-base').click();
    cy.getByCy('refresh-wars-btn').click();
    cy.getByCy('refresh-wars-btn').should('not.be.disabled');
    cy.getByCy('knowledge-base-panel').should('contain.text', '0');
  });

  it('stats table shows empty state when no alliances', () => {
    cy.navTo('admin');
    cy.getByCy('tab-knowledge-base').click();
    cy.getByCy('snapshot-stats-table').should('not.exist');
    cy.getByCy('knowledge-base-panel').find('p').should('be.visible');
  });

  it('an alliance without war is folded into the outdated section', () => {
    setupAllianceOwner('kb-outdated', 'KbOutdatedOwner', 'KbOutdated', 'KBO');
    cy.navTo('admin');
    cy.getByCy('tab-knowledge-base').click();
    cy.getByCy('snapshot-stats-table').should('not.exist');
    cy.getByCy('outdated-alliances-section').find('button').click();
    cy.getByCy('outdated-stats-table').should('contain.text', 'KbOutdated');
  });

  it('an alliance with a recently ended war is listed in the main table', () => {
    setupAllianceOwner('kb-active', 'KbActiveOwner', 'KbActive', 'KBA').then(({ userData, allianceId }) => {
      cy.apiCreateWar(userData.access_token, allianceId, 'OpponentA').then((war) => {
        cy.apiEndWar(userData.access_token, allianceId, war.id, true, 10);
      });
    });
    cy.navTo('admin');
    cy.getByCy('tab-knowledge-base').click();
    cy.getByCy('snapshot-stats-table').should('contain.text', 'KbActive');
    cy.getByCy('outdated-alliances-section').should('not.exist');
  });
});
