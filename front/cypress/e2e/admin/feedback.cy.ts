describe('Admin — Feedback tab', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  function setup() {
    return cy
      .apiBatchSetup([
        { discord_token: 'fb-admin', role: 'admin' },
        { discord_token: 'fb-author', game_pseudo: 'FbAuthor' },
      ])
      .then((users) => {
        const author = users['fb-author'].access_token;
        cy.apiRequest(author, 'POST', '/me/feedback', { topic: 'bug', area: 'war', body: 'War map is slow' });
        cy.apiRequest(author, 'POST', '/me/feedback', { topic: 'other', body: 'Love the app' });
        return cy.wrap(users['fb-admin']);
      });
  }

  it('lists every feedback with its author and counts the unread ones', () => {
    setup().then((admin) => {
      cy.apiLogin(admin.user_id, '/admin?tab=feedback');
      cy.getByCy('admin-tab-feedback').should('contain', '(2)');
      cy.get('[data-cy^="admin-feedback-row-"]').should('have.length', 2);
    });
  });

  it('filters by topic', () => {
    setup().then((admin) => {
      cy.apiLogin(admin.user_id, '/admin?tab=feedback');
      cy.selectOption('admin-feedback-filter-topic', 'Bug');
      cy.get('[data-cy^="admin-feedback-row-"]').should(($rows) => {
        expect($rows).to.have.length(1);
        expect($rows.text()).to.contain('War map is slow');
      });
    });
  });

  it('marks a feedback read when opened, then handled', () => {
    setup().then((admin) => {
      cy.apiLogin(admin.user_id, '/admin?tab=feedback');
      cy.selectOption('admin-feedback-filter-topic', 'Bug');
      cy.getByCy('admin-feedback-body').click();
      cy.getByCy('admin-tab-feedback').should('contain', '(1)');

      cy.selectOption('admin-feedback-status', 'Handled');
      cy.selectOption('admin-feedback-filter-status', 'Handled');
      cy.get('[data-cy^="admin-feedback-row-"]').should('have.length', 1);
    });
  });
});
