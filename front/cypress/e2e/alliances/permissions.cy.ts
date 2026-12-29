import { setupUser, setupOwnerMemberAlliance } from '../../support/e2e';

describe('Alliances – Permissions', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  // =========================================================================
  // Regular member restrictions (using force-join instead of invite+accept)
  // =========================================================================

  it('regular member cannot see invite button', () => {
    setupOwnerMemberAlliance('perm', 'PermOwner', 'PermMember', 'PermAlliance', 'PA').then(({ memberData }) => {
      cy.apiLogin(memberData.user_id, 'alliances');

      cy.getByCy('alliance-card-PermAlliance')
        .should('be.visible')
        .within(() => {
          cy.getByCy('invite-member-toggle').should('not.exist');
          cy.getByCy('member-row-PermMember').should('be.visible');
          cy.getByCy('member-row-PermOwner').should('be.visible');
        });
    });
  });

  it('regular member cannot see pending invitations section', () => {
    setupOwnerMemberAlliance('perm-pending', 'PendingOwner', 'PendingMember', 'PendingAlliance', 'PD').then(
      ({ ownerData, memberData, allianceId }) => {
        // Create a third user and invite them (still pending)
        setupUser('perm-pending-third-token').then((third) => {
          cy.apiCreateGameAccount(third.access_token, 'ThirdPlayer', true).then((thirdAccount) => {
            cy.apiInviteMember(ownerData.access_token, allianceId, thirdAccount.id);
          });
        });

        cy.apiLogin(memberData.user_id, 'alliances');
        cy.getByCy('alliance-card-PendingAlliance')
          .should('be.visible')
          .within(() => {
            // Regular member should NOT see the pending invitations section
            cy.contains('Pending invitations').should('not.exist');
          });
      },
    );
  });

  it('regular member cannot see promote/demote/exclude buttons', () => {
    setupOwnerMemberAlliance('perm-no-actions', 'ActionsOwner', 'ActionsMember', 'ActionsAlliance', 'AC').then(
      ({ memberData }) => {
        cy.apiLogin(memberData.user_id, 'alliances');

        cy.getByCy('alliance-card-ActionsAlliance')
          .should('be.visible')
          .within(() => {
            cy.getByCy('promote-officer-ActionsOwner').should('not.exist');
            cy.getByCy('exclude-member-ActionsOwner').should('not.exist');
            cy.getByCy('member-group-select').should('not.exist');
          });
      },
    );
  });

  // =========================================================================
  // Officer permissions
  // =========================================================================

  it('officer can see invite button but not promote button', () => {
    setupOwnerMemberAlliance('perm-officer', 'OfficerOwner', 'OfficerMember', 'OfficerAlliance', 'OF').then(
      ({ ownerData, memberData, allianceId, memberAccId }) => {
        cy.apiAddOfficer(ownerData.access_token, allianceId, memberAccId);

        cy.apiLogin(memberData.user_id, 'alliances');

        cy.getByCy('alliance-card-OfficerAlliance')
          .should('be.visible')
          .within(() => {
            cy.getByCy('invite-member-toggle').should('be.visible');
            cy.getByCy('promote-officer-OfficerOwner').should('not.exist');
            cy.getByCy('demote-officer-OfficerOwner').should('not.exist');
            cy.getByCy('member-group-select').should('exist');
          });
      },
    );
  });

  it('officer can exclude a plain member but not another officer', () => {
    const ownerToken = 'perm-peer-owner';
    const officerToken = 'perm-peer-officer';
    const peerToken = 'perm-peer-peer';
    const plainToken = 'perm-peer-plain';

    cy.apiBatchSetup([
      {
        discord_token: ownerToken,
        game_pseudo: 'PeerOwner',
        create_alliance: { name: 'PeerAlliance', tag: 'PEER' },
      },
      { discord_token: officerToken, game_pseudo: 'PeerViewer', join_alliance_token: ownerToken },
      { discord_token: peerToken, game_pseudo: 'PeerOfficer', join_alliance_token: ownerToken },
      { discord_token: plainToken, game_pseudo: 'PeerPlain', join_alliance_token: ownerToken },
    ]).then((users) => {
      const owner = users[ownerToken];
      cy.apiAddOfficer(owner.access_token, owner.alliance_id!, users[officerToken].account_id!);
      cy.apiAddOfficer(owner.access_token, owner.alliance_id!, users[peerToken].account_id!);
      cy.apiLogin(users[officerToken].user_id, 'alliances');

      // The plain member first: its entry proves the officer's rights are loaded.
      cy.getByCy('member-actions-PeerPlain').click();
      cy.getByCy('exclude-member-PeerPlain').should('be.visible');

      cy.getByCy('member-row-PeerOfficer').should('exist');
      cy.getByCy('member-actions-PeerOfficer').should('not.exist');
    });
  });
});
