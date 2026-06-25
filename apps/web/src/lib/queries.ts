/**
 * Server-state hooks built on TanStack Query.
 *
 * Mutations are optimistic: status/priority/assignee edits, label changes,
 * reorders, creates and deletes all patch the issue cache synchronously in
 * `onMutate`, roll back on error, and reconcile against the server on settle.
 * That's what makes the list and board feel instant — the UI never waits on a
 * round-trip to reflect an intent.
 */
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import type {
  Comment,
  CreateIssueRequest,
  Issue,
  IssuePriority,
  IssueStatus,
  Label,
  Project,
  TriageRequest,
  User,
  Workspace,
  WorkspaceMember,
} from '@forge/shared';
import { api } from './api';
import { keyBetween } from './order';

export const qk = {
  workspaces: () => ['workspaces'] as const,
  members: (wid: string) => ['members', wid] as const,
  projects: (wid: string) => ['projects', wid] as const,
  labels: (wid: string) => ['labels', wid] as const,
  issues: (wid: string, pid: string) => ['issues', wid, pid] as const,
  comments: (wid: string, pid: string, iid: string) => ['comments', wid, pid, iid] as const,
};

const bySortKey = (a: Issue, b: Issue) =>
  a.order_key < b.order_key ? -1 : a.order_key > b.order_key ? 1 : 0;

// --- Reads -----------------------------------------------------------------

export function useWorkspaces() {
  return useQuery({ queryKey: qk.workspaces(), queryFn: () => api.listWorkspaces() });
}

export function useProjects(wid: string | undefined) {
  return useQuery({
    queryKey: qk.projects(wid ?? ''),
    queryFn: () => api.listProjects(wid!),
    enabled: !!wid,
  });
}

export function useMembers(wid: string | undefined) {
  return useQuery({
    queryKey: qk.members(wid ?? ''),
    queryFn: () => api.listMembers(wid!),
    enabled: !!wid,
  });
}

export function useLabels(wid: string | undefined) {
  return useQuery({
    queryKey: qk.labels(wid ?? ''),
    queryFn: () => api.listLabels(wid!),
    enabled: !!wid,
  });
}

export function useIssues(wid: string | undefined, pid: string | undefined) {
  return useQuery({
    queryKey: qk.issues(wid ?? '', pid ?? ''),
    queryFn: async () => (await api.listIssues(wid!, pid!)).sort(bySortKey),
    enabled: !!wid && !!pid,
  });
}

export function useComments(wid: string, pid: string, iid: string | undefined) {
  return useQuery({
    queryKey: qk.comments(wid, pid, iid ?? ''),
    queryFn: () => api.listComments(wid, pid, iid!),
    enabled: !!iid,
  });
}

// --- Issue mutations -------------------------------------------------------

function patchIssueCache(
  qc: QueryClient,
  wid: string,
  pid: string,
  iid: string,
  patch: Partial<Issue>,
) {
  qc.setQueryData<Issue[]>(qk.issues(wid, pid), (prev) =>
    prev?.map((i) => (i.id === iid ? { ...i, ...patch } : i)),
  );
}

export interface IssuePatch {
  title?: string;
  description?: string | null;
  status?: IssueStatus;
  priority?: IssuePriority;
  assignee_id?: string | null;
}

export function useUpdateIssue(wid: string, pid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, patch }: { id: string; patch: IssuePatch }) =>
      api.updateIssue(wid, pid, id, patch),
    onMutate: async ({ id, patch }) => {
      await qc.cancelQueries({ queryKey: qk.issues(wid, pid) });
      const prev = qc.getQueryData<Issue[]>(qk.issues(wid, pid));
      patchIssueCache(qc, wid, pid, id, patch);
      return { prev };
    },
    onError: (_e, _v, ctx) => {
      if (ctx?.prev) qc.setQueryData(qk.issues(wid, pid), ctx.prev);
    },
    onSettled: () => qc.invalidateQueries({ queryKey: qk.issues(wid, pid) }),
  });
}

/** Reorder (and optionally restatus) an issue relative to two neighbours. */
export function useMoveIssue(wid: string, pid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({
      id,
      prevId,
      nextId,
      status,
    }: {
      id: string;
      prevId: string | null;
      nextId: string | null;
      status?: IssueStatus;
    }) => {
      if (status !== undefined) await api.updateIssue(wid, pid, id, { status });
      return api.moveIssue(wid, pid, id, { prev_id: prevId, next_id: nextId });
    },
    onMutate: async ({ id, prevId, nextId, status }) => {
      await qc.cancelQueries({ queryKey: qk.issues(wid, pid) });
      const prev = qc.getQueryData<Issue[]>(qk.issues(wid, pid));
      const list = prev ?? [];
      const prevKey = prevId ? (list.find((i) => i.id === prevId)?.order_key ?? null) : null;
      const nextKey = nextId ? (list.find((i) => i.id === nextId)?.order_key ?? null) : null;
      patchIssueCache(qc, wid, pid, id, {
        order_key: keyBetween(prevKey, nextKey),
        ...(status !== undefined ? { status } : {}),
      });
      return { prev };
    },
    onError: (_e, _v, ctx) => {
      if (ctx?.prev) qc.setQueryData(qk.issues(wid, pid), ctx.prev);
    },
    onSettled: () => qc.invalidateQueries({ queryKey: qk.issues(wid, pid) }),
  });
}

export function useCreateIssue(wid: string, pid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (body: CreateIssueRequest) => api.createIssue(wid, pid, body),
    onMutate: async (body) => {
      await qc.cancelQueries({ queryKey: qk.issues(wid, pid) });
      const prev = qc.getQueryData<Issue[]>(qk.issues(wid, pid)) ?? [];
      const lastKey = prev.at(-1)?.order_key ?? null;
      const now = new Date().toISOString();
      const optimistic: Issue = {
        id: `optimistic-${now}`,
        project_id: pid,
        // Real number is assigned by the server; placeholder until it responds.
        number: 0,
        title: body.title,
        description: body.description ?? null,
        status: body.status ?? 'backlog',
        priority: body.priority ?? 'none',
        assignee_id: body.assignee_id ?? null,
        created_by: '',
        order_key: keyBetween(lastKey, null),
        created_at: now,
        updated_at: now,
        label_ids: body.label_ids ?? [],
      };
      qc.setQueryData<Issue[]>(qk.issues(wid, pid), [...prev, optimistic]);
      return { prev };
    },
    onError: (_e, _v, ctx) => {
      if (ctx?.prev) qc.setQueryData(qk.issues(wid, pid), ctx.prev);
    },
    onSettled: () => qc.invalidateQueries({ queryKey: qk.issues(wid, pid) }),
  });
}

export function useDeleteIssue(wid: string, pid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.deleteIssue(wid, pid, id),
    onMutate: async (id) => {
      await qc.cancelQueries({ queryKey: qk.issues(wid, pid) });
      const prev = qc.getQueryData<Issue[]>(qk.issues(wid, pid));
      qc.setQueryData<Issue[]>(qk.issues(wid, pid), (p) => p?.filter((i) => i.id !== id));
      return { prev };
    },
    onError: (_e, _v, ctx) => {
      if (ctx?.prev) qc.setQueryData(qk.issues(wid, pid), ctx.prev);
    },
    onSettled: () => qc.invalidateQueries({ queryKey: qk.issues(wid, pid) }),
  });
}

export function useSetIssueLabels(wid: string, pid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, labelIds }: { id: string; labelIds: string[] }) =>
      api.setIssueLabels(wid, pid, id, { label_ids: labelIds }),
    onMutate: async ({ id, labelIds }) => {
      await qc.cancelQueries({ queryKey: qk.issues(wid, pid) });
      const prev = qc.getQueryData<Issue[]>(qk.issues(wid, pid));
      patchIssueCache(qc, wid, pid, id, { label_ids: labelIds });
      return { prev };
    },
    onError: (_e, _v, ctx) => {
      if (ctx?.prev) qc.setQueryData(qk.issues(wid, pid), ctx.prev);
    },
    onSettled: () => qc.invalidateQueries({ queryKey: qk.issues(wid, pid) }),
  });
}

// --- Comments --------------------------------------------------------------

export function useCreateComment(wid: string, pid: string, iid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (body: string) => api.createComment(wid, pid, iid, { body }),
    onSuccess: (c) =>
      qc.setQueryData<Comment[]>(qk.comments(wid, pid, iid), (prev) => [...(prev ?? []), c]),
  });
}

export function useDeleteComment(wid: string, pid: string, iid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (cid: string) => api.deleteComment(wid, pid, iid, cid),
    onMutate: async (cid) => {
      await qc.cancelQueries({ queryKey: qk.comments(wid, pid, iid) });
      const prev = qc.getQueryData<Comment[]>(qk.comments(wid, pid, iid));
      qc.setQueryData<Comment[]>(qk.comments(wid, pid, iid), (p) => p?.filter((c) => c.id !== cid));
      return { prev };
    },
    onError: (_e, _v, ctx) => {
      if (ctx?.prev) qc.setQueryData(qk.comments(wid, pid, iid), ctx.prev);
    },
  });
}

// --- Workspace / project / label creation ----------------------------------

export function useCreateWorkspace() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => api.createWorkspace({ name }),
    onSuccess: (ws) => {
      qc.setQueryData<Workspace[]>(qk.workspaces(), (prev) => [...(prev ?? []), ws]);
    },
  });
}

export function useCreateProject(wid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, description }: { name: string; description?: string }) =>
      api.createProject(wid, { name, description }),
    onSuccess: (p) => {
      qc.setQueryData<Project[]>(qk.projects(wid), (prev) => [...(prev ?? []), p]);
    },
  });
}

export function useCreateLabel(wid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, color }: { name: string; color?: string }) =>
      api.createLabel(wid, { name, color }),
    onSuccess: (l) => qc.setQueryData<Label[]>(qk.labels(wid), (prev) => [...(prev ?? []), l]),
  });
}

// --- AI assist -------------------------------------------------------------

/** Turn a brain-dump into proposed issues (server-side; nothing is created). */
export function useBrainDump(wid: string, pid: string) {
  return useMutation({ mutationFn: (text: string) => api.brainDump(wid, pid, { text }) });
}

/** Suggest priority/labels/assignee for an issue or draft. */
export function useTriage(wid: string, pid: string) {
  return useMutation({ mutationFn: (body: TriageRequest) => api.triage(wid, pid, body) });
}

/** Summarize what's at risk across the project's open issues. */
export function useRisk(wid: string, pid: string) {
  return useMutation({ mutationFn: () => api.risk(wid, pid) });
}

// --- Derived helpers --------------------------------------------------------

/** Stable FRG-n refs per project, assigned by creation order. */
export function buildRefMap(issues: Issue[]): Map<string, number> {
  const ordered = [...issues].sort((a, b) =>
    a.created_at < b.created_at ? -1 : a.created_at > b.created_at ? 1 : 0,
  );
  const map = new Map<string, number>();
  ordered.forEach((i, idx) => map.set(i.id, idx + 1));
  return map;
}

export function memberLookup(members: WorkspaceMember[] | undefined): Map<string, WorkspaceMember> {
  const m = new Map<string, WorkspaceMember>();
  for (const mem of members ?? []) m.set(mem.user_id, mem);
  return m;
}

export type { User };
