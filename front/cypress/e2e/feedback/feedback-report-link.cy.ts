describe('Feedback — reporting a failed AI import', () => {
  beforeEach(() => {
    cy.truncateDb();
  });

  it('opens the feedback dialog prefilled from a failed import', () => {
    cy.apiBatchSetup([{ discord_token: 'fb-vision', game_pseudo: 'FbVision' }]).then((users) => {
      cy.intercept('GET', '**/api/back/vision/imports/current*', {
        body: {
          id: '00000000-0000-4000-8000-000000000001',
          status: 'failed',
          screens_total: 2,
          screens_done: 2,
          created_at: new Date().toISOString(),
          predictions_count: 0,
        },
      });
      cy.apiLogin(users['fb-vision'].user_id, 'roster');

      cy.getByCy('vision-banner').within(() => {
        cy.getByCy('feedback-report-link').click();
      });
      cy.getByCy('feedback-dialog').should('be.visible');
      cy.getByCy('feedback-topic').should('contain', 'Bug');
      cy.getByCy('feedback-area').should('contain', 'AI import');
    });
  });
});
