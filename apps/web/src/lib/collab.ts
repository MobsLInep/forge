/**
 * Realtime collaboration layer (Phase 3).
 *
 * `useCollabProject` is the single source the project views read from. In a live
 * deployment it backs the board/list with a Yjs document synced over the
 * `forge-sync` WebSocket server (via `@hocuspocus/provider`): field edits and
 * reorders merge as CRDT changes, the server writes them through to Postgres,
 * and awareness drives presence (who's viewing / editing).
 *
 * In offline mock mode (`VITE_FORGE_MOCK=1`, no sync server) it transparently
 * falls back to the Phase-2 REST mutations and localStorage-backed data, so the
 * e2e suite and offline screenshots are unaffected.
 *
 * Source of truth: the relational record (loaded via REST) owns issue
 * *existence* and immutable fields (labels, timestamps, refs); the Yjs document
 * owns the live, collaboratively-edited fields. The two are merged for display
 * (`mergeIssues`) — Yjs overlays REST.
 */
import { useEffect, useMemo, useRef, useState } from 'react';
import * as Y from 'yjs';
import { HocuspocusProvider } from '@hocuspocus/provider';
import {
  projectSyncUrl,
  type CreateIssueRequest,
  type Issue,
  type IssueStatus,
} from '@forge/shared';
import { loadToken, USE_MOCK } from './api';
import { useAuth } from './auth';
import {
  useCreateIssue,
  useDeleteIssue,
  useIssues,
  useMoveIssue,
  useUpdateIssue,
} from './queries';
import { keyBetween } from './order';

/** Connection state surfaced to the status indicator. */
export type ConnStatus = 'local' | 'connecting' | 'connected' | 'disconnected';

/** One remote collaborator, derived from Yjs awareness. */
export interface Peer {
  clientId: number;
  user: PresenceUser;
  editingIssueId: string | null;
}

export interface PresenceUser {
  id: string;
  name: string;
  color: string;
}

/** The live, collaboratively-editable fields stored per issue in the Yjs doc. */
export interface LiveFields {
  title?: string;
  description?: string | null;
  status?: IssueStatus;
  priority?: Issue['priority'];
  assignee_id?: string | null;
  order_key?: string;
}

const LIVE_KEYS = [
  'title',
  'description',
  'status',
  'priority',
  'assignee_id',
  'order_key',
] as const;

const PRESENCE_COLORS = [
  '#f97316',
  '#22d3ee',
  '#a78bfa',
  '#34d399',
  '#f472b6',
  '#facc15',
  '#60a5fa',
  '#fb7185',
];

/** Deterministic per-user colour so a person looks the same to everyone. */
export function colorForUser(id: string): string {
  let hash = 0;
  for (let i = 0; i < id.length; i += 1) hash = (hash * 31 + id.charCodeAt(i)) | 0;
  return PRESENCE_COLORS[Math.abs(hash) % PRESENCE_COLORS.length]!;
}

// --- Pure Yjs <-> Issue mapping (unit-tested) -----------------------------

/** Read the whole issues map into a plain `{ id: fields }` record. */
export function readLiveFields(issues: Y.Map<Y.Map<unknown>>): Record<string, LiveFields> {
  const out: Record<string, LiveFields> = {};
  issues.forEach((inner, id) => {
    if (!(inner instanceof Y.Map)) return;
    const fields: LiveFields = {};
    for (const key of LIVE_KEYS) {
      const v = inner.get(key);
      if (v !== undefined) (fields as Record<string, unknown>)[key] = v;
    }
    out[id] = fields;
  });
  return out;
}

/** Write an issue's live fields into the map (creating its inner map). */
export function writeIssue(issues: Y.Map<Y.Map<unknown>>, issue: Issue): void {
  const inner = new Y.Map<unknown>();
  inner.set('title', issue.title);
  inner.set('status', issue.status);
  inner.set('priority', issue.priority);
  inner.set('order_key', issue.order_key);
  if (issue.description != null) inner.set('description', issue.description);
  if (issue.assignee_id != null) inner.set('assignee_id', issue.assignee_id);
  issues.set(issue.id, inner);
}

/** Merge live Yjs fields over the durable REST records for display. */
export function mergeIssues(
  rest: Issue[],
  live: Record<string, LiveFields>,
  projectId: string,
): Issue[] {
  const seen = new Set<string>();
  const merged = rest.map((issue) => {
    seen.add(issue.id);
    const overlay = live[issue.id];
    return overlay ? { ...issue, ...stripUndefined(overlay) } : issue;
  });
  // Issues a peer created that our REST cache hasn't caught up to yet.
  for (const [id, fields] of Object.entries(live)) {
    if (seen.has(id)) continue;
    merged.push(issueFromLive(id, fields, projectId));
  }
  return merged;
}

function stripUndefined<T extends object>(obj: T): Partial<T> {
  const out: Partial<T> = {};
  for (const [k, v] of Object.entries(obj)) {
    if (v !== undefined) (out as Record<string, unknown>)[k] = v;
  }
  return out;
}

function issueFromLive(id: string, fields: LiveFields, projectId: string): Issue {
  const now = new Date().toISOString();
  return {
    id,
    project_id: projectId,
    // Server-authoritative; a purely-live issue (no REST row yet) has no number.
    number: 0,
    title: fields.title ?? 'Untitled',
    description: fields.description ?? null,
    status: fields.status ?? 'backlog',
    priority: fields.priority ?? 'none',
    assignee_id: fields.assignee_id ?? null,
    created_by: '',
    order_key: fields.order_key ?? '',
    created_at: now,
    updated_at: now,
    label_ids: [],
  };
}

// --- The hook --------------------------------------------------------------

export interface CollabProject {
  issues: Issue[];
  isLoading: boolean;
  status: ConnStatus;
  peers: Peer[];
  patch: (id: string, patch: Partial<Issue>) => void;
  move: (args: { id: string; prevId: string | null; nextId: string | null; status?: IssueStatus }) => void;
  create: (body: CreateIssueRequest) => void;
  remove: (id: string) => void;
  /** Publish (via presence) which issue this user is currently editing. */
  setEditing: (issueId: string | null) => void;
}

/**
 * Resolve the sync server's base WebSocket URL.
 *
 * `VITE_SYNC_BASE_URL=auto` (the production single-origin Docker build) derives
 * `ws(s)://<current-host>` from `window.location`, so the same image works
 * behind any hostname and over TLS — the web container's nginx reverse-proxies
 * `/sync` to forge-sync. An explicit absolute base (the dev default
 * `ws://localhost:8081`) is passed through unchanged; `undefined` lets the
 * shared client fall back to its own default.
 */
function resolveSyncBase(): string | undefined {
  const v = import.meta.env.VITE_SYNC_BASE_URL as string | undefined;
  if (v === 'auto') {
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    return `${proto}//${window.location.host}`;
  }
  return v;
}

export function useCollabProject(
  wid: string | undefined,
  pid: string | undefined,
): CollabProject {
  const { user } = useAuth();
  const { data: restIssues, isLoading } = useIssues(wid, pid);
  const update = useUpdateIssue(wid ?? '', pid ?? '');
  const move = useMoveIssue(wid ?? '', pid ?? '');
  const create = useCreateIssue(wid ?? '', pid ?? '');
  const del = useDeleteIssue(wid ?? '', pid ?? '');

  const token = loadToken();
  const live = !USE_MOCK && !!token && !!pid;

  const docRef = useRef<Y.Doc | null>(null);
  const issuesRef = useRef<Y.Map<Y.Map<unknown>> | null>(null);
  const providerRef = useRef<HocuspocusProvider | null>(null);

  const [liveFields, setLiveFields] = useState<Record<string, LiveFields>>({});
  const [status, setStatus] = useState<ConnStatus>(live ? 'connecting' : 'local');
  const [peers, setPeers] = useState<Peer[]>([]);

  useEffect(() => {
    if (!live || !pid || !token) return;

    const doc = new Y.Doc();
    const issuesMap = doc.getMap<Y.Map<unknown>>('issues');
    docRef.current = doc;
    issuesRef.current = issuesMap;

    const refresh = () => setLiveFields(readLiveFields(issuesMap));
    issuesMap.observeDeep(refresh);

    const syncBase = resolveSyncBase();
    const provider = new HocuspocusProvider({
      url: projectSyncUrl(pid, token, syncBase),
      name: `project:${pid}`,
      document: doc,
      token,
      onStatus: ({ status: s }) => setStatus(s as ConnStatus),
      onSynced: () => refresh(),
      onAwarenessChange: ({ states }) => {
        const myId = doc.clientID;
        setPeers(
          states
            .filter((s) => s.clientId !== myId && s.user)
            .map((s) => ({
              clientId: s.clientId,
              user: s.user as PresenceUser,
              editingIssueId: (s.editingIssueId as string | null) ?? null,
            })),
        );
      },
    });
    providerRef.current = provider;

    const presence: PresenceUser = {
      id: user?.id ?? 'anon',
      name: user?.name ?? 'Someone',
      color: colorForUser(user?.id ?? 'anon'),
    };
    provider.setAwarenessField('user', presence);
    provider.setAwarenessField('editingIssueId', null);

    return () => {
      issuesMap.unobserveDeep(refresh);
      provider.destroy();
      doc.destroy();
      docRef.current = null;
      issuesRef.current = null;
      providerRef.current = null;
      setPeers([]);
    };
    // Recreate the connection only when the project or identity changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [live, pid, token, user?.id]);

  // Seed any REST issues missing from the live doc (first open / late arrivals).
  useEffect(() => {
    if (!live || status !== 'connected') return;
    const map = issuesRef.current;
    const doc = docRef.current;
    if (!map || !doc || !restIssues) return;
    const missing = restIssues.filter((i) => !map.has(i.id));
    if (missing.length === 0) return;
    doc.transact(() => {
      for (const issue of missing) writeIssue(map, issue);
    });
  }, [live, status, restIssues]);

  const merged = useMemo<Issue[]>(() => {
    const base = restIssues ?? [];
    if (!live) return base;
    return mergeIssues(base, liveFields, pid ?? '');
  }, [live, restIssues, liveFields, pid]);

  // --- Mutators (branch on live vs. mock) ---------------------------------

  function editFields(id: string, fields: LiveFields) {
    const map = issuesRef.current;
    const doc = docRef.current;
    if (!map || !doc) return;
    doc.transact(() => {
      const inner = map.get(id);
      if (!inner) return;
      for (const [k, v] of Object.entries(fields)) inner.set(k, v);
    });
  }

  const patch: CollabProject['patch'] = (id, p) => {
    if (live) editFields(id, p as LiveFields);
    else update.mutate({ id, patch: p });
  };

  const moveFn: CollabProject['move'] = ({ id, prevId, nextId, status: s }) => {
    if (live) {
      const prevKey = prevId ? (liveFields[prevId]?.order_key ?? null) : null;
      const nextKey = nextId ? (liveFields[nextId]?.order_key ?? null) : null;
      editFields(id, { order_key: keyBetween(prevKey, nextKey), ...(s ? { status: s } : {}) });
    } else {
      move.mutate({ id, prevId, nextId, status: s });
    }
  };

  const createFn: CollabProject['create'] = (body) => {
    if (live) {
      create.mutate(body, {
        onSuccess: (issue) => {
          const map = issuesRef.current;
          const doc = docRef.current;
          if (map && doc) doc.transact(() => writeIssue(map, issue));
        },
      });
    } else {
      create.mutate(body);
    }
  };

  const removeFn: CollabProject['remove'] = (id) => {
    if (live) {
      const map = issuesRef.current;
      const doc = docRef.current;
      if (map && doc) doc.transact(() => map.delete(id));
    }
    del.mutate(id);
  };

  const setEditing: CollabProject['setEditing'] = (issueId) => {
    providerRef.current?.setAwarenessField('editingIssueId', issueId);
  };

  return {
    issues: merged,
    isLoading,
    status,
    peers,
    patch,
    move: moveFn,
    create: createFn,
    remove: removeFn,
    setEditing,
  };
}
