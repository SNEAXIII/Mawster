import { setupDefenseOwnerAndMember } from '../../support/e2e';

function openExcludeDialog(allianceName: string, pseudo: string) {
  cy.getByCy(`alliance-card-${allianceName}`)
    .should('be.visible')
    .within(() => {
      cy.getByCy(`member-actions-${pseudo}`).click();
    });
  cy.getByCy(`exclude-member-${pseudo}`).click();
}

describe('Alliance – kick with defense clear', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('kicking with the clear box checked empties the member node, Champion included', () => {
    setupDefenseOwnerAndMember('kick-clr', 'KickClrOwner', 'KickClrMember', 'KickClrAlliance', 'KCL').then(
      ({ adminData, ownerData, memberData, allianceId, memberAccId }) => {
        cy.apiGiveChampion(adminData.access_token, memberData.access_token, memberAccId, 'Spider-Man', 'Cosmic').then(
          ({ championUser }) =>
            cy.apiPlaceDefender(ownerData.access_token, allianceId, 1, 1, championUser.id, memberAccId),
        );

        cy.apiLogin(ownerData.user_id, 'defense');
        cy.getByCy('war-node-remove-1').should('exist');

        cy.navTo('alliances');
        openExcludeDialog('KickClrAlliance', 'KickClrMember');
        cy.getByCy('clear-defense-checkbox').click();
        cy.getByCy('clear-defense-checkbox').should('have.attr', 'data-state', 'checked');
        cy.getByCy('confirm-text-input').type('confirm');
        cy.getByCy('confirmation-dialog-confirm').click();
        cy.getByCy('member-row-KickClrMember').should('not.exist');

        cy.navTo('defense');
        cy.getByCy('war-node-1').should('exist');
        // A release keeps the Champion without a Player: its remove button and "???" line would stay.
        cy.getByCy('war-node-remove-1').should('not.exist');
        cy.getByCy('war-node-unassigned-1').should('not.exist');
      },
    );
  });

  it('reopening the dialog unchecks the clear box, and the kick keeps the Champion on its node', () => {
    setupDefenseOwnerAndMember('kick-keep', 'KickKeepOwner', 'KickKeepMember', 'KickKeepAlliance', 'KKP').then(
      ({ adminData, ownerData, memberData, allianceId, memberAccId }) => {
        cy.apiGiveChampion(adminData.access_token, memberData.access_token, memberAccId, 'Spider-Man', 'Cosmic').then(
          ({ championUser }) =>
            cy.apiPlaceDefender(ownerData.access_token, allianceId, 1, 1, championUser.id, memberAccId),
        );

        cy.apiLogin(ownerData.user_id, 'alliances');
        openExcludeDialog('KickKeepAlliance', 'KickKeepMember');
        cy.getByCy('clear-defense-checkbox').should('have.attr', 'data-state', 'unchecked');
        cy.getByCy('clear-defense-checkbox').click();
        cy.getByCy('clear-defense-checkbox').should('have.attr', 'data-state', 'checked');
        cy.getByCy('confirmation-dialog-cancel').click();
        cy.getByCy('clear-defense-checkbox').should('not.exist');

        openExcludeDialog('KickKeepAlliance', 'KickKeepMember');
        cy.getByCy('clear-defense-checkbox').should('have.attr', 'data-state', 'unchecked');
        cy.getByCy('confirm-text-input').type('confirm');
        cy.getByCy('confirmation-dialog-confirm').click();
        cy.getByCy('member-row-KickKeepMember').should('not.exist');

        cy.navTo('defense');
        cy.getByCy('war-node-remove-1').should('exist');
        cy.getByCy('war-node-unassigned-1').should('exist');
      },
    );
  });
});
