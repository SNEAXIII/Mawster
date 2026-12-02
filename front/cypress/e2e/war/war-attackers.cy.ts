import { setupAttackerScenario, confirmAction, openWarNode, BACKEND } from '../../support/e2e';
function goToAttackersMode(userId: string) {
  cy.apiLogin(userId, 'war');
  cy.getByCy('war-mode-attackers').click();
  cy.expandAttackerGroups();
}

describe('War – Attackers mode', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  // ── Attackers mode is selected by default ─────────────────────────────────

  it('attackers panel is visible by default (Attackers mode)', () => {
    setupAttackerScenario('atk-panel').then(({ ownerData }) => {
      cy.apiLogin(ownerData.user_id, 'war');
      cy.getByCy('war-mode-attackers').should('have.class', 'bg-primary');
    });
  });

  // ── Assign attacker via API and check sidebar ─────────────────────────────

  it('assigned attacker appears in the attacker panel', () => {
    setupAttackerScenario('atk-sidebar').then(({ ownerData, memberData, allianceId, warId, championUserId }) => {
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      goToAttackersMode(ownerData.user_id);
      cy.getByCy('attacker-entry-node-10').scrollIntoView().should('be.visible');
    });
  });

  // ── KO increment / decrement ──────────────────────────────────────────────

  it('member can increment and decrement KO count', () => {
    setupAttackerScenario('atk-ko').then(({ memberData, ownerData, allianceId, warId, championUserId }) => {
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      goToAttackersMode(ownerData.user_id);

      cy.getByCy('ko-value-node-10').should('have.text', '0');
      cy.getByCy('ko-inc-node-10').click();
      cy.getByCy('ko-value-node-10').should('have.text', '1');
      cy.getByCy('ko-inc-node-10').click();
      cy.getByCy('ko-value-node-10').should('have.text', '2');
      cy.getByCy('ko-dec-node-10').click();
      cy.getByCy('ko-value-node-10').should('have.text', '1');
    });
  });

  // ── Remove attacker ───────────────────────────────────────────────────────

  it('member can remove an assigned attacker', () => {
    setupAttackerScenario('atk-remove').then(({ memberData, ownerData, allianceId, warId, championUserId }) => {
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      goToAttackersMode(ownerData.user_id);

      cy.getByCy('attacker-entry-node-10').scrollIntoView().should('be.visible');
      confirmAction('remove-attacker-node-10');
      cy.getByCy('attacker-entry-node-10').should('not.exist');
    });
  });

  it('removing an attacker resets the KO count to 0', () => {
    setupAttackerScenario('atk-ko-reset').then(({ memberData, ownerData, allianceId, warId, championUserId }) => {
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      goToAttackersMode(ownerData.user_id);

      cy.getByCy('ko-inc-node-10').click();
      cy.getByCy('ko-value-node-10').should('have.text', '1');
      cy.getByCy('ko-inc-node-10').click();
      cy.getByCy('ko-value-node-10').should('have.text', '2');

      confirmAction('remove-attacker-node-10');
      cy.getByCy('attacker-entry-node-10').should('not.exist');

      // Re-assign and verify KO is reset
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      cy.reload();
      cy.expandAttackerGroups();
      cy.getByCy('attacker-entry-node-10').scrollIntoView().should('be.visible');
      cy.getByCy('ko-value-node-10').should('have.text', '0');
    });
  });

  // ── Assign via UI (click node in Attackers mode) ──────────────────────────

  it('member can assign attacker by clicking a node in Attackers mode', () => {
    setupAttackerScenario('atk-ui').then(({ ownerData }) => {
      goToAttackersMode(ownerData.user_id);

      openWarNode(10);
      cy.getByCy('war-attacker-search').should('be.visible');
      cy.getByCy('attacker-card-Wolverine').should('be.visible').click();
      cy.getByCy('attacker-entry-node-10').scrollIntoView().should('be.visible');
    });
  });

  // ── Node without defender shows warning ──────────────────────────────────

  it('clicking node without defender shows warning toast', () => {
    setupAttackerScenario('atk-warn').then(({ ownerData }) => {
      goToAttackersMode(ownerData.user_id);

      openWarNode(20);
      cy.getByCy('war-attacker-search').should('not.exist');
    });
  });

  // ── KO and remove buttons hidden when no attacker ────────────────────────

  it('ko buttons and remove button are hidden in selector when no attacker is assigned', () => {
    setupAttackerScenario('atk-no-attacker-btns').then(({ ownerData }) => {
      goToAttackersMode(ownerData.user_id);

      openWarNode(10);
      cy.getByCy('war-attacker-search').should('be.visible');
      cy.getByCy('attacker-entry-node-10').should('be.visible');
      cy.getByCy('ko-counter-node-10').should('not.exist');
      cy.getByCy('remove-attacker-node-10').should('not.exist');
    });
  });

  it('ko buttons and remove button appear in panel after assigning an attacker', () => {
    setupAttackerScenario('atk-btns-appear').then(({ memberData, ownerData, allianceId, warId, championUserId }) => {
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      goToAttackersMode(ownerData.user_id);

      cy.getByCy('attacker-entry-node-10').scrollIntoView().should('be.visible');
      cy.getByCy('ko-counter-node-10').should('be.visible');
      cy.getByCy('remove-attacker-node-10').should('be.visible');
    });
  });

  // ── x/3 counter visible in panel ─────────────────────────────────────────

  it('attacker panel shows x/3 counter per member', () => {
    setupAttackerScenario('atk-count').then(({ memberData, ownerData, allianceId, warId, championUserId }) => {
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      goToAttackersMode(ownerData.user_id);
      cy.contains('1/3').scrollIntoView().should('be.visible');
    });
  });

  it('selector counts one attacker champion used on two nodes once', () => {
    const prefix = 'atk-selcount';
    const pseudo = `${prefix}Member`.slice(0, 16);
    setupAttackerScenario(prefix).then(({ adminToken, memberData, ownerData, allianceId, warId, championUserId }) => {
      cy.apiLoadChampion(adminToken, 'Captain Marvel', 'Cosmic').then((champs: { id: string }[]) => {
        cy.apiPlaceWarDefender(ownerData.access_token, allianceId, warId, 1, 1, champs[0].id, 7, 3, 0);
        cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 1, championUserId);
        cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      });
      goToAttackersMode(ownerData.user_id);

      openWarNode(10);
      cy.getByCy('war-attacker-search').should('be.visible');
      cy.getByCy(`war-attacker-group-count-${pseudo}`).should('have.text', '1/3');
      cy.getByCy(`war-attacker-group-${pseudo}`).should('have.text', `${pseudo} 1/3`);
    });
  });

  it('selector counts a synergy champion toward the member limit', () => {
    const prefix = 'atk-selsyn';
    const pseudo = `${prefix}Member`.slice(0, 16);
    setupAttackerScenario(prefix, { memberRoster: [{ champion: 'Iron Man', rarity: '6r4' }] }).then(
      ({ memberData, ownerData, allianceId, warId, championUserId, memberChampionUserIds }) => {
        cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
        cy.apiAddWarSynergy(
          memberData.access_token,
          allianceId,
          warId,
          1,
          memberChampionUserIds['Iron Man'],
          championUserId,
        );
        goToAttackersMode(ownerData.user_id);

        openWarNode(10);
        cy.getByCy(`war-attacker-group-count-${pseudo}`).should('have.text', '2/3');
      },
    );
  });

  // ── Attacker selector dialog: close without crash ────────────────────────

  it('closing the attacker selector dialog does not crash the page', () => {
    setupAttackerScenario('atk-dialog-close').then(({ ownerData }) => {
      goToAttackersMode(ownerData.user_id);

      openWarNode(10);
      cy.getByCy('war-attacker-search').should('be.visible');

      // Close via Escape — regression: used to crash during close animation
      cy.get('body').type('{esc}');
      cy.getByCy('war-attacker-search').should('not.exist');

      // Page should still be functional — reopen the dialog
      openWarNode(10);
      cy.getByCy('war-attacker-search').should('be.visible');
    });
  });

  it('attacker entry row is visible inside the selector dialog when attacker is assigned', () => {
    setupAttackerScenario('atk-dialog-entry').then(({ memberData, ownerData, allianceId, warId, championUserId }) => {
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);
      goToAttackersMode(ownerData.user_id);

      openWarNode(10);
      cy.getByCy('war-attacker-search').should('be.visible');
      cy.getByCy('war-attacker-search').find('[data-cy="attacker-entry-node-10"]').should('be.visible');
    });
  });

  // ── Member sees their own assigned attacks ────────────────────────────────

  it('member can see their own assigned attacks in the attacker panel', () => {
    setupAttackerScenario('atk-member-view').then(({ memberData, allianceId, warId, championUserId }) => {
      cy.apiAssignWarAttacker(memberData.access_token, allianceId, warId, 1, 10, championUserId);

      // Log in as the member (not the owner/officer)
      cy.apiLogin(memberData.user_id, 'war');

      cy.getByCy('attacker-entry-node-10').scrollIntoView().should('be.visible');
    });
  });

  // ── Cross-alliance leak guard ──────────────────────────────────────────────

  it('available-attackers scoped to alliance and battlegroup — outsider yields empty list', () => {
    cy.apiBatchSetup([
      {
        discord_token: 'wpa-owner-a',
        game_pseudo: 'wpaOwnerA',
        create_alliance: { name: 'Wpa Alliance A', tag: 'WPA' },
        battlegroup: 1,
        champions: [{ name: 'Wpa Roster Champ', champion_class: 'Tech' }],
        create_war: { opponent_name: 'Wpa Opponent' },
      },
      {
        discord_token: 'wpa-owner-b',
        game_pseudo: 'wpaOwnerB',
        create_alliance: { name: 'Wpa Alliance B', tag: 'WPB' },
        battlegroup: 1,
        roster: [{ champion: 'Wpa Roster Champ', rarity: '7r3' }],
      },
    ]).then((users) => {
      const ownerA = users['wpa-owner-a'];
      const ownerB = users['wpa-owner-b'];

      cy.request({
        method: 'GET',
        url: `${BACKEND}/alliances/${ownerA.alliance_id}/wars/${ownerA.war_id}/bg/1/available-attackers?attacker_id=${ownerB.account_id}`,
        headers: { Authorization: `Bearer ${ownerA.access_token}` },
      })
        .its('body')
        .should('have.length', 0);
    });
  });
});
