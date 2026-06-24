import { expect, test, type Page } from '@playwright/test';

/**
 * End-to-end flows against the mock backend (VITE_FORGE_MOCK=1): sign in, then
 * the three core interactions a user lives in — create an issue, move it across
 * the board, and edit it. Each test re-seeds by clearing the mock's localStorage
 * so runs are independent.
 */

async function signIn(page: Page) {
  await page.addInitScript(() => localStorage.clear());
  await page.goto('/');
  await expect(page).toHaveURL(/\/login/);
  await page.getByRole('button', { name: 'Sign in' }).click();
  // Lands on the first project's list view.
  await expect(page.getByRole('button', { name: /New issue/ })).toBeVisible();
}

test('create an issue from the command palette', async ({ page }) => {
  await signIn(page);

  await page.keyboard.press('ControlOrMeta+k');
  await expect(page.getByPlaceholder('Type a command or search…')).toBeFocused();
  await page.keyboard.type('Add dark-mode toggle');
  await page.getByText('Create issue “Add dark-mode toggle”').click();

  await expect(page.getByText('Add dark-mode toggle')).toBeVisible();
});

test('create an issue from the New issue button', async ({ page }) => {
  await signIn(page);

  await page.getByRole('button', { name: /New issue/ }).click();
  const input = page.getByPlaceholder('Issue title — press Enter to add, Esc to cancel');
  await input.fill('Audit color contrast');
  await input.press('Enter');

  await expect(page.getByText('Audit color contrast')).toBeVisible();
});

test('move an issue across the board', async ({ page }) => {
  await signIn(page);
  await page.getByRole('button', { name: 'Board view' }).click();

  const todo = page.locator('section', { hasText: 'Todo' }).first();
  const inProgress = page.locator('section', { hasText: 'In Progress' }).first();

  // "Optimistic updates for status changes" starts in Todo.
  const card = page.getByText('Optimistic updates for status changes');
  await expect(todo.getByText('Optimistic updates for status changes')).toBeVisible();

  await card.dragTo(inProgress);

  await expect(inProgress.getByText('Optimistic updates for status changes')).toBeVisible();
});

test('edit an issue from the detail panel', async ({ page }) => {
  await signIn(page);

  await page.getByText('Dense list virtualization').click();
  const panel = page.getByRole('dialog');
  await expect(panel).toBeVisible();

  // Change status via the header picker.
  await panel.getByRole('button', { name: /^Status:/ }).click();
  await page.getByRole('option', { name: 'In Progress' }).click();

  await expect(panel.getByRole('button', { name: 'Status: In Progress' })).toBeVisible();
});
