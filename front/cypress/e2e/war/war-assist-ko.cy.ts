import { setupAttackerScenario } from '../../support/e2e';

describe('War – Assistor KO', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('records attacker and assistor KOs under one cap and carries 2+1 to the fight record', () => {
    setupAttackerScenario('wako', { ownerRoster: [{ champion: 'Iron Man', rarity: '7r3' }] }).then(
      ({ memberData, ownerData, allianceId, warId, championUserId, ownerChampionUserIds }) => {
        cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
        cy.apiRequest(ownerData.access_token, 'POST', `/alliances/${allianceId}/wars/${warId}/bg/1/node/10/assist`, {
          champion_user_id: ownerChampionUserIds['Iron Man'],
        });
        cy.intercept('PATCH', '**/node/10/ko').as('updateKo');
        cy.intercept('PATCH', '**/node/10/assist/ko').as('updateAssistKo');

        cy.openWarAttackerPanel(ownerData.user_id);

        cy.getByCy('ko-inc-node-10').click();
        cy.getByCy('ko-inc-node-10').click();
        cy.getByCy('ko-value-node-10').should('have.text', '2');
        cy.getByCy('assist-ko-inc-node-10').scrollIntoView().click();
        cy.getByCy('assist-ko-value-node-10').should('have.text', '1');

        cy.getByCy('ko-total-node-10').should('have.text', '2+1 KO');
        cy.getByCy('ko-inc-node-10').should('be.disabled');
        cy.getByCy('assist-ko-inc-node-10').should('be.disabled');
        cy.getByCy('war-member-kos-wakoMember').should('have.text', '2 KO');
        cy.getByCy('war-member-kos-wakoOwner').should('have.text', '1 KO');

        cy.wait('@updateKo').its('response.statusCode').should('eq', 200);
        cy.wait('@updateAssistKo').its('response.statusCode').should('eq', 200);

        cy.apiEndWar(ownerData.access_token, allianceId, warId, true, 10).then(() => {
          cy.apiLogin(ownerData.user_id, '/game/knowledge-base?season_selector=all');
          cy.get('[data-cy^="fight-record-ko-"]').should('have.length', 1).and('have.text', '2+1');
        });
      },
    );
  });
});
