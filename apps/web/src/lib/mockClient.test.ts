import { beforeEach, describe, expect, it } from 'vitest';
import { MockForgeClient } from './mockClient';

async function context() {
  const api = new MockForgeClient();
  const [ws] = await api.listWorkspaces();
  const projects = await api.listProjects(ws!.id);
  const project = projects[0]!;
  return { api, wid: ws!.id, pid: project.id };
}

describe('MockForgeClient', () => {
  beforeEach(() => localStorage.clear());

  it('seeds a workspace, project and ordered issues', async () => {
    const { api, wid, pid } = await context();
    const issues = await api.listIssues(wid, pid);
    expect(issues.length).toBeGreaterThan(5);
    // listIssues returns rows sorted ascending by order_key.
    const keys = issues.map((i) => i.order_key);
    expect([...keys].sort()).toEqual(keys);
  });

  it('appends new issues after the last order key', async () => {
    const { api, wid, pid } = await context();
    const before = await api.listIssues(wid, pid);
    const lastKey = before[before.length - 1]!.order_key;
    const created = await api.createIssue(wid, pid, { title: 'Fresh issue' });
    expect(created.order_key > lastKey).toBe(true);
  });

  it('reorders an issue to the head via move', async () => {
    const { api, wid, pid } = await context();
    const issues = await api.listIssues(wid, pid);
    const mover = issues[3]!;
    const head = issues[0]!;
    const moved = await api.moveIssue(wid, pid, mover.id, {
      prev_id: null,
      next_id: head.id,
    });
    expect(moved.order_key < head.order_key).toBe(true);
    const after = await api.listIssues(wid, pid);
    expect(after[0]!.id).toBe(mover.id);
  });

  it('updates status and toggles labels', async () => {
    const { api, wid, pid } = await context();
    const [issue] = await api.listIssues(wid, pid);
    const updated = await api.updateIssue(wid, pid, issue!.id, { status: 'done' });
    expect(updated.status).toBe('done');
    const relabeled = await api.setIssueLabels(wid, pid, issue!.id, { label_ids: [] });
    expect(relabeled.label_ids).toEqual([]);
  });

  // --- AI assist (mirrors the Rust mock provider) --------------------------

  it('brain-dumps a note into discrete issues with a detected dependency', async () => {
    const { api, wid, pid } = await context();
    const res = await api.brainDump(wid, pid, {
      text: 'need to ship auth this week, the login page is broken, and we should add password reset, also the deploy script keeps failing',
    });
    expect(res.provider).toBe('mock');
    expect(res.issues.length).toBeGreaterThanOrEqual(3);
    for (const issue of res.issues) {
      expect(issue.title.length).toBeGreaterThan(0);
      expect(['none', 'low', 'medium', 'high', 'urgent']).toContain(issue.priority);
    }
    // Suggested labels are filtered to ones that exist in the workspace.
    const names = new Set((await api.listLabels(wid)).map((l) => l.name));
    for (const issue of res.issues) {
      for (const label of issue.labels) expect(names.has(label)).toBe(true);
    }
    // A dependency was detected, and every index is in range.
    const deps = res.issues.flatMap((i) => i.depends_on);
    expect(deps.length).toBeGreaterThan(0);
    for (const d of deps) expect(d).toBeLessThan(res.issues.length);
  });

  it('grounds the risk summary in real issues only', async () => {
    const { api, wid, pid } = await context();
    const validIds = new Set((await api.listIssues(wid, pid)).map((i) => i.id));
    const res = await api.risk(wid, pid);
    expect(res.provider).toBe('mock');
    expect(typeof res.summary).toBe('string');
    for (const risk of res.risks) {
      expect(risk.issue_ids.length).toBeGreaterThan(0);
      for (const id of risk.issue_ids) expect(validIds.has(id)).toBe(true);
    }
  });

  it('triages an issue with a grounded assignee and labels', async () => {
    const { api, wid, pid } = await context();
    const memberIds = new Set((await api.listMembers()).map((m) => m.user_id));
    const labelNames = new Set((await api.listLabels(wid)).map((l) => l.name));
    const res = await api.triage(wid, pid, { title: 'Login page is broken on Safari' });
    expect(['none', 'low', 'medium', 'high', 'urgent']).toContain(res.priority);
    if (res.assignee_id) expect(memberIds.has(res.assignee_id)).toBe(true);
    for (const l of res.labels) expect(labelNames.has(l)).toBe(true);
  });
});
