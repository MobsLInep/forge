import { expect, test, request as playwrightRequest, type APIRequestContext } from '@playwright/test';

/**
 * Full multi-user happy path against a REAL stack (api + sync + Postgres).
 *
 * Two distinct users share one project; one creates/edits an issue and the
 * other sees it propagate live over the realtime sync server. This is the
 * end-to-end proof that auth, workspace membership, REST, and Yjs collaboration
 * all work together — not against the in-memory mock.
 *
 * Requires a running stack. The CI `e2e` workflow brings up the prod compose
 * (single origin) and points `E2E_BASE_URL` / `E2E_API_URL` at it. Skipped when
 * no real API is configured, so the default mock e2e run is unaffected.
 */

const API = process.env.E2E_API_URL ?? 'http://localhost:8088/api';
const TOKEN_KEY = 'forge.token';
const PASSWORD = 'supersecret-e2e';

test.skip(!process.env.E2E_API_URL, 'real-stack e2e: set E2E_API_URL to run');

type Session = { token: string; userId: string; email: string };

async function register(api: APIRequestContext, label: string): Promise<Session> {
  const email = `${label}-${Date.now()}-${Math.floor(Math.random() * 1e6)}@example.com`;
  const res = await api.post(`${API}/auth/register`, {
    data: { email, name: label, password: PASSWORD },
  });
  expect(res.ok(), `register ${label}: ${res.status()}`).toBeTruthy();
  const body = await res.json();
  return { token: body.token, userId: body.user.id, email };
}

test('two users collaborate on one project in real time', async ({ browser }) => {
  const api = await playwrightRequest.newContext();

  // --- Seed two users sharing one workspace/project (via the real API) ------
  const alice = await register(api, 'alice');
  const bob = await register(api, 'bob');

  const wsRes = await api.post(`${API}/workspaces`, {
    headers: { authorization: `Bearer ${alice.token}` },
    data: { name: 'E2E Co' },
  });
  expect(wsRes.ok(), `create workspace: ${wsRes.status()}`).toBeTruthy();
  const wid = (await wsRes.json()).id;

  // Alice invites Bob, so both are members of the same workspace.
  const memberRes = await api.post(`${API}/workspaces/${wid}/members`, {
    headers: { authorization: `Bearer ${alice.token}` },
    data: { email: bob.email },
  });
  expect(memberRes.ok(), `add member: ${memberRes.status()}`).toBeTruthy();

  const projRes = await api.post(`${API}/workspaces/${wid}/projects`, {
    headers: { authorization: `Bearer ${alice.token}` },
    data: { name: 'Realtime' },
  });
  expect(projRes.ok(), `create project: ${projRes.status()}`).toBeTruthy();
  const pid = (await projRes.json()).id;
  await api.dispose();

  // --- Open the project as each user in its own browser context -------------
  const projectUrl = `/w/${wid}/p/${pid}`;

  const open = async (session: Session) => {
    const ctx = await browser.newContext({ baseURL: process.env.E2E_BASE_URL });
    const page = await ctx.newPage();
    await page.addInitScript(
      ([key, token]) => localStorage.setItem(key, token),
      [TOKEN_KEY, session.token] as const,
    );
    await page.goto(projectUrl);
    // The board is ready once the New-issue affordance is present.
    await expect(page.getByRole('button', { name: /New issue/ })).toBeVisible({ timeout: 30_000 });
    return { ctx, page };
  };

  const a = await open(alice);
  const b = await open(bob);

  // --- Alice creates an issue; Bob must see it live -------------------------
  const title = `Ship realtime ${Date.now()}`;
  await a.page.getByRole('button', { name: /New issue/ }).click();
  const input = a.page.getByPlaceholder('Issue title — press Enter to add, Esc to cancel');
  await input.fill(title);
  await input.press('Enter');

  // Alice sees her own issue…
  await expect(a.page.getByText(title)).toBeVisible({ timeout: 15_000 });
  // …and Bob sees it propagate over the sync server without reloading.
  await expect(b.page.getByText(title)).toBeVisible({ timeout: 20_000 });

  await a.ctx.close();
  await b.ctx.close();
});
