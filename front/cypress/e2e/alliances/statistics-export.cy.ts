import { joinAsVisitor } from '../../support/e2e';
import {
  addStatsForPlayer,
  openStatsAs,
  removeAllianceMember,
  selectMemberFilter,
  withWarScenario,
  withWarScenarioTwoPlayers,
} from './statistics-helpers';

describe('Alliance statistics – image export button', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('is visible and enabled for the owner once a war has ended', () => {
    withWarScenario('stat-exown', 'Enemy').then(({ ownerToken, ownerUserId, allianceId, champId, cuId, warId }) => {
      addStatsForPlayer(ownerToken, allianceId, warId, champId, cuId, 10, 0);
      cy.apiEndWar(ownerToken, allianceId, warId, true, 10);
      openStatsAs(ownerUserId);

      cy.getByCy('statistics-export-image-btn').should('be.visible').and('be.enabled');
    });
  });

  it('is visible and enabled for a Visitor of the alliance', () => {
    withWarScenario('stat-exvis', 'Enemy').then(({ ownerToken, allianceId, champId, cuId, warId }) => {
      addStatsForPlayer(ownerToken, allianceId, warId, champId, cuId, 10, 0);
      cy.apiEndWar(ownerToken, allianceId, warId, true, 10);

      cy.apiBatchSetup([{ discord_token: 'stat-exvis-visitor', game_pseudo: 'ExvisVisitor' }]).then((users) => {
        const visitor = users['stat-exvis-visitor'];
        joinAsVisitor(ownerToken, visitor.access_token, allianceId, visitor.account_id!);
        openStatsAs(visitor.user_id);

        cy.getByCy('statistics-export-image-btn').should('be.visible').and('be.enabled');
      });
    });
  });

  it('is disabled when the member filter leaves only former members', () => {
    withWarScenarioTwoPlayers('stat-exfmr', 'Enemy').then(
      ({ ownerToken, ownerUserId, allianceId, memberAccId, champId, cuOwnerId, cuMemberId, warId }) => {
        addStatsForPlayer(ownerToken, allianceId, warId, champId, cuOwnerId, 10, 0);
        addStatsForPlayer(ownerToken, allianceId, warId, champId, cuMemberId, 11, 0);
        cy.apiEndWar(ownerToken, allianceId, warId, true, 10);
        removeAllianceMember(ownerToken, allianceId, memberAccId);
        openStatsAs(ownerUserId);

        // Enabled first, so the disabled state below comes from the filter, not from loading.
        cy.getByCy('statistics-export-image-btn').should('be.enabled');
        selectMemberFilter('Former members');
        cy.getByCy('statistics-export-image-btn').should('be.visible').and('be.disabled');
      },
    );
  });
});
