import type { BatchSetupChampionSpec, BatchSetupRosterSpec } from '../../support/index';
import { putPlanNode } from '../../support/e2e';

const SHARED = 'Spider-Man';
const UNPLACED = 'Magneto';
const BG2_ONLY = 'Hulk';
// No loaded champion's name contains it, so a match proves the alias is searched.
const DOOM_ALIAS = 'victor';

const CHAMPIONS: BatchSetupChampionSpec[] = [
  { name: 'Spider-Man', champion_class: 'Cosmic' },
  { name: 'Wolverine', champion_class: 'Mutant' },
  { name: 'Iron Man', champion_class: 'Tech' },
  { name: 'Doctor Doom', champion_class: 'Mystic', is_ascendable: true, alias: DOOM_ALIAS },
  { name: 'Blade', champion_class: 'Skill' },
  { name: 'Hulk', champion_class: 'Science' },
  { name: 'Storm', champion_class: 'Mutant' },
  { name: 'Thor', champion_class: 'Cosmic' },
  { name: 'Black Widow', champion_class: 'Skill' },
  { name: UNPLACED, champion_class: 'Mutant' },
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

/** Active plans on BG1 (owner) and BG2 (second member) sharing Spider-Man; Magneto is loaded, never placed. */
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

function expectTiles(prefix: string, count: number, placed?: boolean): void {
  cy.get(`[data-cy^="${prefix}"]`).should(($els) => {
    expect($els).to.have.length(count);
    if (placed === undefined) return;
    $els.each((_, el) => {
      expect(el.dataset.placed).to.eq(String(placed));
    });
  });
}

function expectBadges(championId: string, bgs: number[]): void {
  cy.getByCy(`diversity-alliance-tile-${championId}`)
    .should('have.length', 1)
    .and('have.attr', 'data-placed', String(bgs.length > 0))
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

  it('Alliance mode lists the whole catalog, placed champions with their Battlegroups', () => {
    setupDiversity().then(({ viewerId, championIds }) => {
      cy.apiLogin(viewerId, 'defense');
      openDiversity('alliance');
      expectTiles('diversity-alliance-tile-', CHAMPIONS.length);
      expectBadges(championIds[SHARED], [1, 2]);
      BG1_ROSTER.filter((e) => e.champion !== SHARED).forEach((e) => expectBadges(championIds[e.champion], [1]));
      BG2_ROSTER.filter((e) => e.champion !== SHARED).forEach((e) => expectBadges(championIds[e.champion], [2]));
      expectBadges(championIds[UNPLACED], []);
    });
  });

  it('Group mode opens on the header Battlegroup with its placements ranked', () => {
    setupDiversity().then(({ viewerId, championIds }) => {
      cy.apiLogin(viewerId, 'defense');
      openDiversity('group');
      cy.getByCy('diversity-bg-1').should('have.attr', 'aria-pressed', 'true');
      expectTiles('diversity-group-tile-', CHAMPIONS.length);
      BG1_ROSTER.forEach((entry, i) => {
        cy.getByCy(`diversity-group-tile-${championIds[entry.champion]}`)
          .should('have.attr', 'data-placed', 'true')
          .within(() => {
            cy.getByCy('diversity-group-label').should('have.text', BG1_LABELS[i]);
          });
      });
      cy.getByCy(`diversity-group-tile-${championIds[BG2_ONLY]}`)
        .should('have.attr', 'data-placed', 'false')
        .within(() => {
          cy.getByCy('diversity-group-label').should('not.exist');
        });
    });
  });

  it('Group mode greys the whole catalog for a Battlegroup without an active plan', () => {
    setupDiversity().then(({ viewerId }) => {
      cy.apiLogin(viewerId, 'defense');
      openDiversity('group');
      cy.getByCy('diversity-bg-3').click();
      cy.getByCy('diversity-no-active-plan').should('be.visible');
      expectTiles('diversity-group-tile-', CHAMPIONS.length, false);
      cy.getByCy('defense-bg-1').should('have.attr', 'aria-pressed', 'true');
    });
  });

  it('the search filters the grid by name', () => {
    setupDiversity().then(({ viewerId, championIds }) => {
      cy.apiLogin(viewerId, 'defense');
      openDiversity('alliance');
      cy.getByCy('diversity-search').type('Wolverine');
      expectTiles('diversity-alliance-tile-', 1, true);
      cy.getByCy(`diversity-alliance-tile-${championIds.Wolverine}`).should('exist');
      cy.getByCy('diversity-search').clear().type(DOOM_ALIAS);
      expectTiles('diversity-alliance-tile-', 1, true);
      cy.getByCy(`diversity-alliance-tile-${championIds['Doctor Doom']}`).should('exist');
      cy.getByCy('diversity-search').clear().type('zzzz');
      cy.getByCy('diversity-empty').should('be.visible');
      cy.get('[data-cy^="diversity-alliance-tile-"]').should('not.exist');
    });
  });
});
