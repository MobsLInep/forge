/**
 * Unit tests for the collaborative mapping layer — pure Yjs <-> Issue logic, no
 * network. Includes the core convergence property two real clients rely on.
 */
import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import type { Issue } from '@forge/shared';
import { mergeIssues, readLiveFields, writeIssue } from './collab';

function issue(id: string, over: Partial<Issue> = {}): Issue {
  return {
    id,
    project_id: 'p',
    number: 1,
    title: `Title ${id}`,
    description: null,
    status: 'backlog',
    priority: 'none',
    assignee_id: null,
    created_by: 'u',
    order_key: 'a0',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    label_ids: [],
    ...over,
  };
}

function issuesMap(doc: Y.Doc) {
  return doc.getMap<Y.Map<unknown>>('issues');
}

describe('readLiveFields / writeIssue', () => {
  it('round-trips an issue through the doc', () => {
    const doc = new Y.Doc();
    const map = issuesMap(doc);
    writeIssue(map, issue('1', { title: 'Hello', status: 'todo', priority: 'high', order_key: 'a5' }));

    const live = readLiveFields(map);
    expect(live['1']).toEqual({
      title: 'Hello',
      status: 'todo',
      priority: 'high',
      order_key: 'a5',
    });
  });
});

describe('mergeIssues', () => {
  it('overlays live fields over the durable REST record', () => {
    const rest = [issue('1', { title: 'old', order_key: 'a0', label_ids: ['L1'] })];
    const merged = mergeIssues(rest, { '1': { title: 'new', order_key: 'a9' } }, 'p');
    expect(merged[0]!.title).toBe('new');
    expect(merged[0]!.order_key).toBe('a9');
    // Immutable fields stay from the relational record.
    expect(merged[0]!.label_ids).toEqual(['L1']);
  });

  it('includes issues that exist only in the live doc (peer just created)', () => {
    const merged = mergeIssues([], { '2': { title: 'peer card', order_key: 'b0' } }, 'p');
    expect(merged).toHaveLength(1);
    expect(merged[0]!.id).toBe('2');
    expect(merged[0]!.title).toBe('peer card');
  });
});

describe('convergence', () => {
  it('two docs editing different issues converge to the same state', () => {
    const d1 = new Y.Doc();
    const d2 = new Y.Doc();

    // d1 seeds two issues, then d2 syncs from d1.
    writeIssue(issuesMap(d1), issue('a', { order_key: 'a0' }));
    writeIssue(issuesMap(d1), issue('b', { order_key: 'a1' }));
    Y.applyUpdate(d2, Y.encodeStateAsUpdate(d1));

    // Concurrent reorders to *different* issues.
    issuesMap(d1).get('a')!.set('order_key', 'x');
    issuesMap(d2).get('b')!.set('order_key', 'y');

    // Exchange updates both ways.
    const u1 = Y.encodeStateAsUpdate(d1);
    const u2 = Y.encodeStateAsUpdate(d2);
    Y.applyUpdate(d2, u1);
    Y.applyUpdate(d1, u2);

    const live1 = readLiveFields(issuesMap(d1));
    const live2 = readLiveFields(issuesMap(d2));
    expect(live1).toEqual(live2);
    expect(live1['a']!.order_key).toBe('x');
    expect(live1['b']!.order_key).toBe('y');
  });
});
