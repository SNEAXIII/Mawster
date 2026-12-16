import { setupAssignedAttacker, setupAttackerScenario, openWarNode } from '../../support/e2e';

type ToggleViaApi = (token: string, allianceId: string, warId: string, battlegroup: number, nodeNumber: number) => void;

// planning-error and fight-not-done are the same node button behind two flags:
// officer- and strategist-only, hidden until an attacker is assigned, toggling an amber highlight.
// Only the bodies are shared — each spec still declares its own it() titles, so the
// test list stays readable in the file it belongs to.
export function nodeFlagButtonBehaviour(flag: string, prefix: string, toggleViaApi: ToggleViaApi) {
  const button = `${flag}-node-10`;
  const dialog = 'fight-flag-dialog-10';

  return {
    hiddenWithoutAttacker: () => {
      setupAttackerScenario(`${prefix}-no-atk`).then(({ ownerData }) => {
        cy.goToWarMode(ownerData.user_id, 'attackers');
        openWarNode(10);
        cy.getByCy(button).should('not.exist');
      });
    },

    visibleForOfficer: () => {
      setupAssignedAttacker(`${prefix}-appears`).then(({ ownerData }) => {
        cy.goToWarMode(ownerData.user_id, 'attackers');
        cy.getByCy(button).should('be.visible');
      });
    },

    visibleForStrategist: () => {
      setupAssignedAttacker(`${prefix}-strategist`).then(({ ownerData, memberData, allianceId, memberAccId }) => {
        cy.apiAddStrategist(ownerData.access_token, allianceId, memberAccId);
        cy.goToWarMode(memberData.user_id, 'attackers');
        cy.getByCy(button).should('be.visible');
      });
    },

    hiddenForMember: () => {
      setupAssignedAttacker(`${prefix}-member`).then(({ memberData }) => {
        cy.apiLogin(memberData.user_id, 'war');
        cy.getByCy(button).should('not.exist');
      });
    },

    marksNode: () => {
      setupAssignedAttacker(`${prefix}-toggle-on`).then(({ ownerData }) => {
        cy.goToWarMode(ownerData.user_id, 'attackers');
        cy.getByCy(button).click();
        cy.getByCy(dialog).should('be.visible');
        cy.getByCy('confirmation-dialog-confirm').click();
        cy.getByCy(button).should('have.class', 'bg-amber-500');
      });
    },

    cancelKeepsNode: () => {
      setupAssignedAttacker(`${prefix}-cancel`).then(({ ownerData }) => {
        cy.goToWarMode(ownerData.user_id, 'attackers');
        cy.getByCy(button).click();
        cy.getByCy('confirmation-dialog-cancel').click();
        cy.getByCy(dialog).should('not.exist');
        cy.getByCy(button).should('not.have.class', 'bg-amber-500');
      });
    },

    // Clearing a flag gives the ratio back: it goes through without a dialog.
    unmarksNode: () => {
      setupAssignedAttacker(`${prefix}-toggle-off`).then(({ ownerData, allianceId, warId }) => {
        toggleViaApi(ownerData.access_token, allianceId, warId, 1, 10);
        cy.goToWarMode(ownerData.user_id, 'attackers');
        cy.getByCy(button).click();
        cy.getByCy(dialog).should('not.exist');
        cy.getByCy(button).should('not.have.class', 'bg-amber-500');
      });
    },
  };
}
