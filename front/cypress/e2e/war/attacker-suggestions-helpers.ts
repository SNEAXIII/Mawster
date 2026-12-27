import { openWarNode, setupAttackerScenario, type AttackerScenario, type SetupExtras } from '../../support/e2e';

/** The node setupAttackerScenario puts its defender, Iron Man, on. */
export const NODE = 10;

export interface PastFights {
  attacker: string;
  /** One fight per entry. Each gets its own season: an import is unique per matchup, node and season. */
  kos: number[];
  defender?: string;
  node?: number;
}

const champion = (name: string) => ({ name, champion_class: 'Mutant' });
const cyName = (name: string) => name.replaceAll(/\s+/g, '-');

/** setupAttackerScenario plus past fights against Iron Man, all in ended seasons. */
export function setupSuggestions(
  prefix: string,
  history: PastFights[],
  { champions = [], ...rosters }: Omit<SetupExtras, 'champions'> & { champions?: string[] } = {},
): Cypress.Chainable<AttackerScenario> {
  const seasonCount = Math.max(0, ...history.map((h) => h.kos.length));
  cy.apiBatchSetup([
    {
      discord_token: `${prefix}-seasons`,
      seasons: Array.from({ length: seasonCount }, (_, i) => ({ number: i + 1, status: 'ended' as const })),
    },
  ]);
  return setupAttackerScenario(prefix, { champions: champions.map(champion), ...rosters }).then((scenario) => {
    const ids = scenario.championIds;
    const rows = history.flatMap(({ attacker, kos, defender = 'Iron Man', node = NODE }) =>
      kos.map((ko, i) => ({
        champion_id: ids[attacker],
        defender_champion_id: ids[defender],
        node_number: node,
        season_name: `S${i + 1}`,
        ko_count: ko,
      })),
    );
    if (rows.length > 0) {
      cy.apiImportFightRecords(scenario.ownerData.access_token, scenario.allianceId, rows)
        .its('body.imported')
        .should('eq', rows.length);
    }
    return cy.wrap(scenario, { log: false });
  });
}

/** Log in, switch to attackers mode, open a node and wait for its suggestions to be answered. */
export function openSuggestions(userId: string, node = NODE) {
  cy.intercept('GET', /\/suggested-attackers/).as('suggestions');
  cy.goToWarMode(userId, 'attackers');
  openWarNode(node);
  cy.getByCy('war-attacker-search').should('be.visible');
  cy.wait('@suggestions').its('response.statusCode').should('eq', 200);
}

export const suggestedCard = (name: string) => cy.getByCy(`suggested-card-${cyName(name)}`);

/** A Player's button, inside one champion's card: the same Player can be on several cards. */
export const suggestedPlayer = (name: string, pseudo: string) =>
  suggestedCard(name).find(`[data-cy="suggested-player-${pseudo}"]`);

/** The suggested champions, all of them and in this order. */
export function expectSuggested(...names: string[]) {
  cy.get('[data-cy^="suggested-card-"]').should(($cards) => {
    const order = [...$cards].map((el) => el.dataset.cy);
    expect(order).to.deep.equal(names.map((name) => `suggested-card-${cyName(name)}`));
  });
}

export const expectRate = (name: string, rate: string) =>
  cy.getByCy(`suggested-rate-${cyName(name)}`).should('have.text', rate);
