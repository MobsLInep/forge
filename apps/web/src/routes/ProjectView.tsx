/**
 * A project's workspace: the toolbar (view switch, sort, search, quick-add),
 * the list or board, the keyboard navigation layer (j/k/enter/s/p/a/x), and the
 * detail panel. This is where the views, inline editors, and shortcuts meet.
 */
import { useEffect, useMemo, useRef, useState } from 'react';
import { useParams } from '@tanstack/react-router';
import type { Issue } from '@forge/shared';
import { buildRefMap, useLabels, useMembers, useProjects } from '../lib/queries';
import { useCollabProject, type ConnStatus, type Peer } from '../lib/collab';
import { PRIORITY_RANK, STATUS_ORDER } from '../lib/meta';
import { useAuth } from '../lib/auth';
import { isDesktop, notifyDesktop, OPEN_ISSUE_EVENT, type IssueTarget } from '../lib/desktop';
import { useUI } from '../lib/ui';
import { useHotkeys } from '../lib/hotkeys';
import { IssueList } from '../components/IssueList';
import { Board, type MoveArgs } from '../components/Board';
import { IssueDetail } from '../components/IssueDetail';
import { Button, Spinner } from '../components/ui';
import { ConnectionDot, PresenceAvatars } from '../components/Presence';
import type { EditTarget, SortKey } from '../components/viewTypes';
import { OptionMenu } from '../components/Menu';

type ViewMode = 'list' | 'board';

const SORTS: { id: SortKey; label: string }[] = [
  { id: 'manual', label: 'Manual order' },
  { id: 'priority', label: 'Priority' },
  { id: 'status', label: 'Status' },
  { id: 'updated', label: 'Last updated' },
  { id: 'title', label: 'Title' },
];

export function ProjectView() {
  const { wid, pid } = useParams({ from: '/w/$wid/p/$pid' });
  const { data: projects } = useProjects(wid);
  const project = projects?.find((p) => p.id === pid);
  const { data: members } = useMembers(wid);
  const { data: labels } = useLabels(wid);

  // The collaborative layer is the single source for issues + their mutations:
  // live (Yjs over the sync server) in a real deployment, REST-backed in mock
  // mode. See lib/collab.ts.
  const collab = useCollabProject(wid, pid);
  const issues = collab.issues;
  const isLoading = collab.isLoading;

  const { activeIssueId, openIssue, closeIssue, setSelectedIssueId, paletteOpen, helpOpen } =
    useUI();
  const { user } = useAuth();

  // Deep links (forge://issue/<wid>/<pid>/<iid>) navigate here, then ask this
  // mounted view to open the issue panel. Desktop-only; a no-op on the web.
  useEffect(() => {
    function onOpen(e: Event) {
      const detail = (e as CustomEvent<IssueTarget>).detail;
      if (detail && detail.pid === pid) openIssue(detail.iid);
    }
    window.addEventListener(OPEN_ISSUE_EVENT, onOpen);
    return () => window.removeEventListener(OPEN_ISSUE_EVENT, onOpen);
  }, [pid, openIssue]);

  // Native desktop notification when an issue becomes assigned to me. We diff
  // assignee_id across renders and skip the first load so there's no storm.
  const prevAssignees = useRef<Map<string, string | null> | null>(null);
  useEffect(() => {
    if (!isDesktop() || !user) return;
    const list = issues ?? [];
    const current = new Map(list.map((i) => [i.id, i.assignee_id ?? null]));
    const prev = prevAssignees.current;
    prevAssignees.current = current;
    if (!prev) return;
    for (const issue of list) {
      const after = issue.assignee_id ?? null;
      if (after === user.id && (prev.get(issue.id) ?? null) !== user.id) {
        void notifyDesktop('Assigned to you', issue.title);
      }
    }
  }, [issues, user]);

  const [view, setView] = useState<ViewMode>('list');
  const [sort, setSort] = useState<SortKey>('manual');
  const [query, setQuery] = useState('');
  const [editing, setEditing] = useState<EditTarget>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement | null>(null);

  const refs = useMemo(() => buildRefMap(issues ?? []), [issues]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    let list = issues ?? [];
    if (q) {
      list = list.filter((i) => {
        const ref = `frg-${refs.get(i.id) ?? ''}`;
        return (
          i.title.toLowerCase().includes(q) ||
          (i.description ?? '').toLowerCase().includes(q) ||
          ref.includes(q)
        );
      });
    }
    return [...list].sort(comparator(sort));
  }, [issues, query, sort, refs]);

  // Keep the keyboard cursor on a still-visible issue and publish it upward so
  // the command palette can act on "the focused issue".
  useEffect(() => {
    if (visible.length === 0) {
      setSelectedId(null);
    } else if (!selectedId || !visible.some((i) => i.id === selectedId)) {
      setSelectedId(visible[0]?.id ?? null);
    }
  }, [visible, selectedId]);
  useEffect(() => setSelectedIssueId(selectedId), [selectedId, setSelectedIssueId]);

  const navEnabled = !paletteOpen && !helpOpen && !activeIssueId && editing === null;

  function moveSelection(delta: number) {
    if (visible.length === 0) return;
    const idx = visible.findIndex((i) => i.id === selectedId);
    const next = Math.max(0, Math.min(visible.length - 1, (idx < 0 ? 0 : idx) + delta));
    const target = visible[next];
    if (!target) return;
    setSelectedId(target.id);
    document.querySelector(`[data-issue-id="${target.id}"]`)?.scrollIntoView({ block: 'nearest' });
  }

  function deleteSelected() {
    if (!selectedId) return;
    if (!window.confirm('Delete this issue? This cannot be undone.')) return;
    collab.remove(selectedId);
  }

  useHotkeys(
    {
      j: () => moveSelection(1),
      k: () => moveSelection(-1),
      enter: () => selectedId && openIssue(selectedId),
      s: () => selectedId && setEditing({ id: selectedId, field: 'status' }),
      p: () => selectedId && setEditing({ id: selectedId, field: 'priority' }),
      a: () => selectedId && setEditing({ id: selectedId, field: 'assignee' }),
      x: deleteSelected,
      b: () => setView('board'),
      l: () => setView('list'),
      '/': () => searchRef.current?.focus(),
    },
    navEnabled,
  );

  const patch = (id: string, p: Partial<Issue>) => collab.patch(id, p);
  const onMove = (args: MoveArgs) => collab.move(args);

  // Publish which issue this user is editing/viewing, for peers' presence.
  useEffect(() => {
    collab.setEditing(activeIssueId ?? editing?.id ?? null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeIssueId, editing]);

  // Group remote collaborators by the issue they're editing.
  const editingByIssue = useMemo(() => {
    const m: Record<string, Peer[]> = {};
    for (const p of collab.peers) {
      if (p.editingIssueId) (m[p.editingIssueId] ??= []).push(p);
    }
    return m;
  }, [collab.peers]);

  return (
    <div className="flex h-full flex-col">
      <Toolbar
        title={project?.name ?? 'Project'}
        count={issues.length}
        view={view}
        setView={setView}
        sort={sort}
        setSort={setSort}
        query={query}
        setQuery={setQuery}
        searchRef={searchRef}
        onCreate={(title) => collab.create({ title })}
        status={collab.status}
        peers={collab.peers}
      />

      {isLoading ? (
        <div className="flex flex-1 items-center justify-center text-ash-500">
          <Spinner size={18} />
        </div>
      ) : visible.length === 0 ? (
        <EmptyState hasQuery={!!query} onCreate={(title) => collab.create({ title })} />
      ) : view === 'list' ? (
        <IssueList
          issues={visible}
          refs={refs}
          members={members ?? []}
          labels={labels ?? []}
          selectedId={selectedId}
          onOpen={openIssue}
          onPatch={patch}
          editing={editing}
          setEditing={setEditing}
        />
      ) : (
        <Board
          issues={visible}
          refs={refs}
          members={members ?? []}
          labels={labels ?? []}
          selectedId={selectedId}
          onOpen={openIssue}
          onPatch={patch}
          onMove={onMove}
          editing={editing}
          setEditing={setEditing}
          editingByIssue={editingByIssue}
        />
      )}

      {activeIssueId && issues.some((i) => i.id === activeIssueId) && (
        <IssueDetail wid={wid} pid={pid} issueId={activeIssueId} onClose={closeIssue} />
      )}
    </div>
  );
}

function comparator(sort: SortKey) {
  const manual = (a: Issue, b: Issue) =>
    a.order_key < b.order_key ? -1 : a.order_key > b.order_key ? 1 : 0;
  return (a: Issue, b: Issue) => {
    switch (sort) {
      case 'priority': {
        const d = PRIORITY_RANK[a.priority] - PRIORITY_RANK[b.priority];
        return d !== 0 ? d : manual(a, b);
      }
      case 'status': {
        const d = STATUS_ORDER.indexOf(a.status) - STATUS_ORDER.indexOf(b.status);
        return d !== 0 ? d : manual(a, b);
      }
      case 'updated':
        return a.updated_at < b.updated_at ? 1 : a.updated_at > b.updated_at ? -1 : 0;
      case 'title':
        return a.title.localeCompare(b.title);
      default:
        return manual(a, b);
    }
  };
}

function Toolbar({
  title,
  count,
  view,
  setView,
  sort,
  setSort,
  query,
  setQuery,
  searchRef,
  onCreate,
  status,
  peers,
}: {
  title: string;
  count: number;
  view: ViewMode;
  setView: (v: ViewMode) => void;
  sort: SortKey;
  setSort: (s: SortKey) => void;
  query: string;
  setQuery: (q: string) => void;
  searchRef: React.MutableRefObject<HTMLInputElement | null>;
  onCreate: (title: string) => void;
  status: ConnStatus;
  peers: Peer[];
}) {
  const [sortOpen, setSortOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState('');

  function submitDraft() {
    const t = draft.trim();
    if (t) onCreate(t);
    setDraft('');
    setAdding(false);
  }

  return (
    <div className="border-b border-iron-800">
      <div className="flex h-12 items-center gap-3 px-4">
        <h1 className="text-md font-semibold text-ash-100">{title}</h1>
        <span className="rounded-full bg-iron-800 px-2 py-0.5 font-mono text-2xs text-ash-400">
          {count}
        </span>

        <div className="ml-2 flex items-center rounded-md border border-iron-700 p-0.5">
          <ViewTab active={view === 'list'} onClick={() => setView('list')} label="List">
            <ListGlyph />
          </ViewTab>
          <ViewTab active={view === 'board'} onClick={() => setView('board')} label="Board">
            <BoardGlyph />
          </ViewTab>
        </div>

        <div className="relative">
          <button
            type="button"
            onClick={() => setSortOpen((o) => !o)}
            className="flex h-7 items-center gap-1.5 rounded-md px-2 text-sm text-ash-300 hover:bg-iron-800 hover:text-ash-100"
          >
            <SortGlyph />
            {SORTS.find((s) => s.id === sort)?.label}
          </button>
          {sortOpen && (
            <OptionMenu
              options={SORTS.map((s) => ({ id: s.id, label: s.label }))}
              selectedIds={[sort]}
              searchable={false}
              width={180}
              onSelect={(id) => {
                setSort(id as SortKey);
                setSortOpen(false);
              }}
              onClose={() => setSortOpen(false)}
            />
          )}
        </div>

        <div className="ml-auto flex items-center gap-3">
          <PresenceAvatars peers={peers} />
          <ConnectionDot status={status} />
          <div className="relative">
            <SearchGlyph />
            <input
              ref={(el) => {
                searchRef.current = el;
              }}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search…  /"
              className="h-7 w-44 rounded-md border border-iron-700 bg-iron-850 pl-7 pr-2 text-sm text-ash-100 placeholder:text-ash-500 focus:w-56 focus:border-ember/50"
            />
          </div>
          <Button variant="primary" className="h-7 px-2.5" onClick={() => setAdding(true)}>
            <span className="text-base leading-none">+</span> New issue
          </Button>
        </div>
      </div>

      {adding && (
        <div className="border-t border-iron-850 px-4 py-2">
          <input
            autoFocus
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={submitDraft}
            onKeyDown={(e) => {
              if (e.key === 'Enter') submitDraft();
              if (e.key === 'Escape') {
                setDraft('');
                setAdding(false);
              }
            }}
            placeholder="Issue title — press Enter to add, Esc to cancel"
            className="h-8 w-full rounded-md border border-iron-700 bg-iron-850 px-3 text-base text-ash-100 placeholder:text-ash-500"
          />
        </div>
      )}
    </div>
  );
}

function ViewTab({
  active,
  onClick,
  label,
  children,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      title={`${label} view`}
      className={`flex h-6 items-center gap-1.5 rounded px-2 text-sm transition-colors ${
        active ? 'bg-iron-700 text-ash-100' : 'text-ash-400 hover:text-ash-200'
      }`}
    >
      {children}
      <span className="hidden sm:inline">{label}</span>
    </button>
  );
}

function EmptyState({ hasQuery, onCreate }: { hasQuery: boolean; onCreate: (t: string) => void }) {
  if (hasQuery) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-1 text-center">
        <p className="text-base text-ash-300">No issues match your search.</p>
        <p className="text-sm text-ash-500">Try a different term, or clear the search.</p>
      </div>
    );
  }
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 text-center">
      <div className="flex h-12 w-12 items-center justify-center rounded-xl border border-iron-700 bg-iron-850 text-ash-400">
        <BoardGlyph />
      </div>
      <div>
        <p className="text-base font-medium text-ash-200">No issues yet</p>
        <p className="mt-0.5 text-sm text-ash-500">Capture the first piece of work to get going.</p>
      </div>
      <Button variant="primary" className="h-8" onClick={() => onCreate('Set up the project')}>
        Create your first issue
      </Button>
    </div>
  );
}

function ListGlyph() {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 14 14"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      aria-hidden
    >
      <path d="M2 3.5h10M2 7h10M2 10.5h10" strokeLinecap="round" />
    </svg>
  );
}
function BoardGlyph() {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 14 14"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      aria-hidden
    >
      <rect x="2" y="2.5" width="3.5" height="9" rx="1" />
      <rect x="8.5" y="2.5" width="3.5" height="6" rx="1" />
    </svg>
  );
}
function SortGlyph() {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 14 14"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      aria-hidden
    >
      <path d="M3 4h8M3 7h5M3 10h3" strokeLinecap="round" />
    </svg>
  );
}
function SearchGlyph() {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 14 14"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      className="pointer-events-none absolute left-2 top-1/2 -translate-y-1/2 text-ash-500"
      aria-hidden
    >
      <circle cx="6" cy="6" r="4" />
      <path d="M9 9l3 3" strokeLinecap="round" />
    </svg>
  );
}
