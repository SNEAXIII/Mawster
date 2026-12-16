describe('Feedback — the end-of-season prompt', () => {
  beforeEach(() => {
    cy.truncateDb();
    // Lets the real prompt through the global stub in support/e2e.ts.
    cy.intercept('GET', '**/api/back/me/feedback-prompt', (req) => req.continue()).as('realPrompt');
  });

  function setupSeason(token: string, withFights: boolean) {
    return cy
      .apiBatchSetup([
        { discord_token: `${token}-admin`, role: 'admin', seasons: [{ number: 1, status: 'ended' }] },
        {
          discord_token: token,
          game_pseudo: 'FbPrompt',
          create_alliance: { name: 'FbPromptAlliance', tag: 'FBP' },
          battlegroup: 1,
          fight_records: withFights ? [{ count: 1, season_number: 1 }] : [],
        },
      ])
      .then((users) => users[token]);
  }

  it('asks a player who fought in the season that just ended', () => {
    setupSeason('fb-prompt', true).then((user) => {
      cy.apiLogin(user.user_id);
      cy.getByCy('feedback-prompt').should('be.visible').and('contain', 'Season 1');
      cy.getByCy('feedback-topic').should('not.exist');
      cy.getByCy('feedback-body').type('Great season');
      cy.getByCy('feedback-submit').click();
      cy.getByCy('feedback-prompt').should('not.exist');

      cy.navTo('/profile?tab=feedback');
      cy.getByCy('my-feedback-item').should('contain', 'Great season');
    });
  });

  it('stays away after "not for this season"', () => {
    setupSeason('fb-decline', true).then((user) => {
      cy.apiLogin(user.user_id);
      cy.getByCy('feedback-prompt-decline').click();
      cy.getByCy('feedback-prompt').should('not.exist');
      cy.reload();
      cy.wait('@realPrompt');
      cy.getByCy('feedback-prompt').should('not.exist');
    });
  });

  it('never asks a player who did not fight', () => {
    setupSeason('fb-nofight', false).then((user) => {
      cy.apiLogin(user.user_id);
      cy.wait('@realPrompt');
      cy.getByCy('feedback-prompt').should('not.exist');
    });
  });
});
