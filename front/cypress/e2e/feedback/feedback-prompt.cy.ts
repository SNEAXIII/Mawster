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
      cy.getByCy('feedback-submit').should('be.disabled');
      // The criteria alone are enough: the comment is optional.
      cy.getByCy('feedback-rating_speed-4').click();
      cy.getByCy('feedback-rating_usefulness-5').click();
      cy.getByCy('feedback-submit').click();
      cy.getByCy('feedback-prompt').should('not.exist');

      cy.navTo('/profile?tab=feedback');
      cy.getByCy('my-feedback-item').should('contain', 'Speed 4').and('contain', 'Usefulness 5');
    });
  });

  it('stays away after "not for this season"', () => {
    setupSeason('fb-decline', true).then((user) => {
      cy.apiLogin(user.user_id);
      cy.getByCy('feedback-prompt-decline').click();
      cy.getByCy('feedback-prompt').should('not.exist');
      // Forget today's local check so the reload asks the API again.
      cy.window().then((win) => {
        Object.keys(win.localStorage)
          .filter((key) => key.startsWith('mawster.feedbackPrompt.'))
          .forEach((key) => win.localStorage.removeItem(key));
      });
      cy.reload();
      cy.wait('@realPrompt');
      cy.getByCy('feedback-prompt').should('not.exist');
    });
  });

  it('asks the API once a day only', () => {
    setupSeason('fb-daily', false).then((user) => {
      cy.apiLogin(user.user_id);
      cy.wait('@realPrompt');
      cy.reload();
      cy.getByCy('feedback-nav-entry').should('be.visible');
      cy.get('@realPrompt.all').should('have.length', 1);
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
