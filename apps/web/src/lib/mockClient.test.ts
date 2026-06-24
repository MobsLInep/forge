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
});
