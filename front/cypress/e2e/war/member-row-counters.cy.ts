import { type AttackerScenario, setupAttackerScenario } from '../../support/e2e';

// Opens the attackers mode as a plain page load: no expand-all, so each group keeps
// its default fold — only the logged-in player's own group starts open.
function openAttackers(userId: string) {
  cy.apiLogin(userId, 'war');
  cy.getByCy('war-mode-attackers').click();
}

// Member attacks node 10 (Iron Man), owner attacks node 2 (Storm): one group each.
function setupTwoGroups(prefix: string) {
  return setupAttackerScenario(prefix, {
    champions: [{ name: 'Storm', champion_class: 'Mutant' }],
    ownerRoster: [{ champion: 'Wolverine', rarity: '7r3' }],
  }).then((scenario: AttackerScenario) => {
    const { ownerData, memberData, allianceId, warId, championUserId, championIds, ownerChampionUserIds } = scenario;
    cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
    cy.apiPlaceWarDefender(ownerData.access_token, allianceId, warId, 1, 2, championIds['Storm'], 7, 3, 0);
    cy.apiAssignWarAttacker(ownerData.access_token, allianceId, warId, 1, 2, ownerChampionUserIds['Wolverine']);
    return cy.wrap(
      { ...scenario, ownerGroup: `${prefix}Owner`.slice(0, 16), memberGroup: `${prefix}Member`.slice(0, 16) },
      { log: false },
    );
  });
}

describe('War – attacker panel member rows', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('opens only the logged-in player group on page load', () => {
    setupTwoGroups('war-mrf').then(({ ownerData, ownerGroup, memberGroup }) => {
      openAttackers(ownerData.user_id);

      cy.getByCy(`war-member-toggle-${ownerGroup}`).should('have.attr', 'aria-expanded', 'true');
      cy.getByCy('attacker-entry-node-2').should('be.visible');
      cy.getByCy(`war-member-toggle-${memberGroup}`).should('have.attr', 'aria-expanded', 'false');
      cy.getByCy('attacker-entry-node-10').should('not.exist');
    });
  });

  it('shows bare fight and KO counters on a folded group, without the attacker count', () => {
    setupTwoGroups('war-mrc').then(({ ownerData, memberGroup }) => {
      openAttackers(ownerData.user_id);

      cy.getByCy(`war-member-toggle-${memberGroup}`).should('have.attr', 'aria-expanded', 'false');
      cy.getByCy(`war-member-fights-${memberGroup}`).should('have.text', '0/1');
      cy.getByCy(`war-member-kos-${memberGroup}`).should('have.text', '0 KO');
      // The portraits already show the attacker slots: no `1/3` counter in the row.
      cy.getByCy(`attacker-member-${memberGroup}`).should('not.contain.text', '1/3');
    });
  });

  it('counts a completed fight and its KOs on a folded group', () => {
    setupTwoGroups('war-mrd').then(({ ownerData, memberData, allianceId, warId, memberGroup }) => {
      cy.apiUpdateWarKo(memberData.access_token, allianceId, warId, 1, 10, 2);
      cy.apiToggleCombatCompleted(memberData.access_token, allianceId, warId, 1, 10);
      openAttackers(ownerData.user_id);

      cy.getByCy(`war-member-fights-${memberGroup}`).should('have.text', '1/1');
      cy.getByCy(`war-member-kos-${memberGroup}`).should('have.text', '2 KO');
    });
  });
});
