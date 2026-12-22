import type { BatchSetupChampionSpec, BatchSetupRosterSpec } from '../../support/index';
import { putPlanNode } from '../../support/e2e';

const SHARED = 'Spider-Man';

const CHAMPIONS: BatchSetupChampionSpec[] = [
  { name: 'Spider-Man', champion_class: 'Cosmic' },
  { name: 'Wolverine', champion_class: 'Mutant' },
  { name: 'Iron Man', champion_class: 'Tech' },
  { name: 'Doctor Doom', champion_class: 'Mystic', is_ascendable: true },
  { name: 'Blade', champion_class: 'Skill' },
  { name: 'Hulk', champion_class: 'Science' },
  { name: 'Storm', champion_class: 'Mutant' },
  { name: 'Thor', champion_class: 'Cosmic' },
  { name: 'Black Widow', champion_class: 'Skill' },
];

// Node n holds roster[n - 1]; each player holds the cap of 5, so both plans are Validated.
const BG1_ROSTER: BatchSetupRosterSpec[] = [
  { champion: 'Spider-Man', rarity: '7r3' },
  { champion: 'Wolverine', rarity: '7r4' },
  { champion: 'Iron Man', rarity: '7r3' },
  { champion: 'Doctor Doom', rarity: '7r5', ascension: 2 },
  { champion: 'Blade', rarity: '7r3' },
];
const BG1_LABELS = ['R3', 'R4', 'R3', 'R5·A2', 'R3'];

const BG2_ROSTER: BatchSetupRosterSpec[] = ['Spider-Man', 'Hulk', 'Storm', 'Thor', 'Black Widow'].map((champion) => ({
  champion,
  rarity: '7r3',
}));

interface DiversitySetup {
  viewerId: string;
  championIds: Record<string, string>;
}

function activatePlan(
  token: string,
  allianceId: string,
  bg: number,
  roster: BatchSetupRosterSpec[],
  championUserIds: Record<string, string>,
): void {
  cy.apiCreatePlan(token, allianceId, bg, `BG${bg} plan`).then((plan) => {
    roster.forEach((entry, i) => putPlanNode(token, allianceId, plan.id, i + 1, championUserIds[entry.champion]));
    cy.apiActivatePlan(token, allianceId, plan.id);
  });
}

/** Active plans on BG1 (owner) and BG2 (second member) sharing Spider-Man; the viewer is a plain member. */
function setupDiversity(): Cypress.Chainable<DiversitySetup> {
  return cy
    .apiBatchSetupFull([
      { discord_token: 'div-admin', role: 'admin', champions: CHAMPIONS },
      {
        discord_token: 'div-owner',
        game_pseudo: 'DivOwner',
        create_alliance: { name: 'DivAlliance', tag: 'DIV' },
        battlegroup: 1,
        roster: BG1_ROSTER,
      },
      {
        discord_token: 'div-bg2',
        game_pseudo: 'DivBgTwo',
        join_alliance_token: 'div-owner',
        battlegroup: 2,
        roster: BG2_ROSTER,
      },
      { discord_token: 'div-viewer', game_pseudo: 'DivViewer', join_alliance_token: 'div-owner' },
    ])
    .then(({ users, champions }) => {
      const owner = users['div-owner'];
      const allianceId = owner.alliance_id!;
      activatePlan(owner.access_token, allianceId, 1, BG1_ROSTER, owner.champion_user_ids);
      activatePlan(owner.access_token, allianceId, 2, BG2_ROSTER, users['div-bg2'].champion_user_ids);
      return cy.wrap({ viewerId: users['div-viewer'].user_id, championIds: champions }, { log: false });
    });
}

function openDiversity(mode: 'alliance' | 'group'): void {
  cy.getByCy('defense-diversity-btn').should('be.enabled').click();
  cy.getByCy('diversity-dialog').should('be.visible');
  cy.getByCy(`diversity-mode-${mode}`).click();
}

function expectBadges(championId: string, bgs: number[]): void {
  cy.getByCy(`diversity-alliance-tile-${championId}`)
    .should('have.length', 1)
    .within(() => {
      [1, 2, 3].forEach((bg) => {
        const badge = cy.getByCy(`diversity-bg-badge-${bg}`);
        if (bgs.includes(bg)) badge.should('have.text', String(bg));
        else badge.should('not.exist');
      });
    });
}

describe('Defense – diversity', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('a regular member opens the diversity dialog', () => {
    setupDiversity().then(({ viewerId }) => {
      cy.apiLogin(viewerId, 'defense');
      cy.getByCy('defense-diversity-btn').should('be.visible').click();
      cy.getByCy('diversity-dialog').should('be.visible');
      cy.getByCy('diversity-mode-alliance').should('be.visible');
    });
  });

  it('Alliance mode lists each champion once with the Battlegroups holding it', () => {
    setupDiversity().then(({ viewerId, championIds }) => {
      cy.apiLogin(viewerId, 'defense');
      openDiversity('alliance');
      cy.get('[data-cy^="diversity-alliance-tile-"]').should('have.length', CHAMPIONS.length);
      expectBadges(championIds[SHARED], [1, 2]);
      BG1_ROSTER.filter((e) => e.champion !== SHARED).forEach((e) => expectBadges(championIds[e.champion], [1]));
      BG2_ROSTER.filter((e) => e.champion !== SHARED).forEach((e) => expectBadges(championIds[e.champion], [2]));
    });
  });

  it('Group mode lists the BG1 placements with their rank and ascension', () => {
    setupDiversity().then(({ viewerId }) => {
      cy.apiLogin(viewerId, 'defense');
      cy.getByCy('defense-bg-1').click();
      openDiversity('group');
      cy.get('[data-cy^="diversity-group-tile-"]').should('have.length', BG1_ROSTER.length);
      BG1_LABELS.forEach((label, i) => {
        cy.getByCy(`diversity-group-tile-${i + 1}`).within(() => {
          cy.getByCy('diversity-group-label').should('have.text', label);
        });
      });
    });
  });

  it('Group mode shows the no-active-plan state for BG3', () => {
    setupDiversity().then(({ viewerId }) => {
      cy.apiLogin(viewerId, 'defense');
      cy.getByCy('defense-bg-3').click();
      openDiversity('group');
      cy.getByCy('diversity-no-active-plan').should('be.visible');
      cy.get('[data-cy^="diversity-group-tile-"]').should('not.exist');
    });
  });
});
