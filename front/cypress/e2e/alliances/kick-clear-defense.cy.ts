import { setupDefenseOwnerAndMember } from '../../support/e2e';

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
        cy.getByCy('alliance-card-KickClrAlliance')
          .should('be.visible')
          .within(() => {
            cy.getByCy('member-actions-KickClrMember').click();
          });
        cy.getByCy('exclude-member-KickClrMember').click();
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
});
