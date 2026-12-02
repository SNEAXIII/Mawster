import { setupAssignedAttacker } from '../../support/e2e';

describe('War – attacker panel member row counters', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  const memberGroup = (prefix: string) => `${prefix}Member`.slice(0, 16);

  it('shows bare fight and KO counters, without the attacker count', () => {
    setupAssignedAttacker('war-mrc').then(({ ownerData }) => {
      cy.goToWarMode(ownerData.user_id, 'attackers');

      const pseudo = memberGroup('war-mrc');
      cy.getByCy(`war-member-fights-${pseudo}`).should('have.text', '0/1');
      cy.getByCy(`war-member-kos-${pseudo}`).should('have.text', '0 KO');
      // The portraits already show the attacker slots: no `1/3` counter in the row.
      cy.getByCy(`attacker-member-${pseudo}`).should('not.contain.text', '1/3');
    });
  });

  it('counts a completed fight and its KOs', () => {
    setupAssignedAttacker('war-mrc-done').then(({ ownerData, memberData, allianceId, warId }) => {
      cy.apiUpdateWarKo(memberData.access_token, allianceId, warId, 1, 10, 2);
      cy.apiToggleCombatCompleted(memberData.access_token, allianceId, warId, 1, 10);
      cy.goToWarMode(ownerData.user_id, 'attackers');

      const pseudo = memberGroup('war-mrc-done');
      cy.getByCy(`war-member-fights-${pseudo}`).should('have.text', '1/1');
      cy.getByCy(`war-member-kos-${pseudo}`).should('have.text', '2 KO');
    });
  });
});
