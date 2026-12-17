describe('Feedback — sending from the menu', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  function login(token: string) {
    return cy.apiBatchSetup([{ discord_token: token, game_pseudo: 'FbSender' }]).then((users) => {
      cy.apiLogin(users[token].user_id);
      return cy.wrap(users[token]);
    });
  }

  it('sends a bug with its area and lists it under My feedback', () => {
    login('fb-send');
    cy.getByCy('feedback-nav-entry').click();
    cy.getByCy('feedback-dialog').should('be.visible');
    cy.selectOption('feedback-topic', 'Bug');
    cy.getByCy('feedback-submit').should('be.disabled');
    cy.selectOption('feedback-area', 'War');
    cy.getByCy('feedback-body').type('The war map does not load');
    cy.getByCy('feedback-rating_speed-4').should('not.exist');
    cy.getByCy('feedback-submit').click();
    cy.getByCy('feedback-dialog').should('not.exist');

    cy.navTo('/profile?tab=feedback');
    cy.getByCy('my-feedback-item').should('have.length', 1).and('contain', 'The war map does not load');
    cy.getByCy('feedback-status-sent').should('exist');
  });

  it('hides the area for "I do not understand"', () => {
    login('fb-confused');
    cy.getByCy('feedback-nav-entry').click();
    cy.selectOption('feedback-topic', 'I do not understand');
    cy.getByCy('feedback-area').should('not.exist');
    cy.getByCy('feedback-body').type('How do I join an alliance?');
    cy.getByCy('feedback-submit').should('not.be.disabled');
  });

  it('points a roster report to the ascension request', () => {
    login('fb-roster');
    cy.getByCy('feedback-nav-entry').click();
    cy.selectOption('feedback-topic', 'Bug');
    cy.getByCy('feedback-ascension-hint').should('not.exist');
    cy.selectOption('feedback-area', 'Roster');
    cy.getByCy('feedback-ascension-hint').should('be.visible');
    cy.getByCy('feedback-ascension-hint-link').click();
    cy.location('pathname').should('eq', '/game/account');
    cy.getByCy('feedback-dialog').should('not.exist');
  });

  it('shows the status an admin set', () => {
    cy.apiBatchSetup([
      { discord_token: 'fb-status-admin', role: 'admin' },
      { discord_token: 'fb-status-user', game_pseudo: 'FbStatus' },
    ]).then((users) => {
      const user = users['fb-status-user'];
      cy.apiRequest(user.access_token, 'POST', '/me/feedback', { topic: 'other', body: 'Nice app' }).then((res) => {
        cy.apiRequest(users['fb-status-admin'].access_token, 'PATCH', `/admin/feedback/${res.body.id}`, {
          status: 'read',
        });
      });
      cy.apiLogin(user.user_id, '/profile?tab=feedback');
      cy.getByCy('feedback-status-read').should('exist');
    });
  });

  it('shows the empty state without feedback', () => {
    login('fb-empty');
    cy.navTo('/profile?tab=feedback');
    cy.getByCy('my-feedback-empty').should('exist');
  });
});
