/**
 * The command palette (⌘/Ctrl-K). A single fuzzy-ranked surface to create
 * issues, jump to projects, and change the focused issue's status/priority/
 * assignee — all without the mouse. It works in two layers: a list of commands,
 * and "pages" a command can push (e.g. "Set status →" opens a status list).
 *
 * Context (current project, the issue under focus) is passed in so the same
 * palette adapts: issue actions only appear when there's an issue to act on.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useNavigate } from '@tanstack/react-router';
import type { Issue, IssuePriority, IssueStatus, Project, WorkspaceMember } from '@forge/shared';
import { useUI } from '../lib/ui';
import { fuzzyScore } from '../lib/fuzzy';
import { PRIORITY_LABEL, PRIORITY_ORDER, STATUS_LABEL, STATUS_ORDER } from '../lib/meta';
import { PriorityIcon, StatusIcon } from './icons';
import { Avatar, useDismiss } from './ui';

interface Cmd {
  id: string;
  title: string;
  group: string;
  keywords?: string;
  icon?: ReactNode;
  hint?: string;
  run: () => void;
}

export interface PaletteContext {
  wid?: string;
  pid?: string;
  projects: Project[];
  members: WorkspaceMember[];
  focusIssue?: Issue;
  onCreateIssue: (title: string) => void;
  onSetStatus: (id: string, status: IssueStatus) => void;
  onSetPriority: (id: string, priority: IssuePriority) => void;
  onSetAssignee: (id: string, assignee: string | null) => void;
  onOpenIssue: (id: string) => void;
  /** Open the brain-dump overlay (only meaningful inside a project). */
  onBrainDump?: () => void;
  /** Open the "what's at risk" review (only meaningful inside a project). */
  onRiskReview?: () => void;
}

type Page = 'root' | 'status' | 'priority' | 'assignee';

export function CommandPalette(ctx: PaletteContext) {
  const { paletteOpen, setPaletteOpen, setHelpOpen } = useUI();
  const navigate = useNavigate();
  const ref = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  const [page, setPage] = useState<Page>('root');
  const [active, setActive] = useState(0);

  const close = () => setPaletteOpen(false);
  useDismiss(ref, close, paletteOpen);

  // Reset transient state every time the palette opens.
  useEffect(() => {
    if (paletteOpen) {
      setQuery('');
      setPage('root');
      setActive(0);
      requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [paletteOpen]);

  const commands = useMemo<Cmd[]>(() => {
    if (page === 'status') {
      return STATUS_ORDER.map((s) => ({
        id: `status-${s}`,
        title: STATUS_LABEL[s],
        group: 'Set status',
        icon: <StatusIcon status={s} />,
        run: () => {
          if (ctx.focusIssue) ctx.onSetStatus(ctx.focusIssue.id, s);
          close();
        },
      }));
    }
    if (page === 'priority') {
      return PRIORITY_ORDER.map((p) => ({
        id: `prio-${p}`,
        title: PRIORITY_LABEL[p],
        group: 'Set priority',
        icon: <PriorityIcon priority={p} />,
        run: () => {
          if (ctx.focusIssue) ctx.onSetPriority(ctx.focusIssue.id, p);
          close();
        },
      }));
    }
    if (page === 'assignee') {
      return [
        {
          id: 'assignee-none',
          title: 'Unassigned',
          group: 'Assign',
          run: () => {
            if (ctx.focusIssue) ctx.onSetAssignee(ctx.focusIssue.id, null);
            close();
          },
        },
        ...ctx.members.map((m) => ({
          id: `assignee-${m.user_id}`,
          title: m.name,
          group: 'Assign',
          keywords: m.email,
          icon: <Avatar name={m.name} url={m.avatar_url} size={16} />,
          run: () => {
            if (ctx.focusIssue) ctx.onSetAssignee(ctx.focusIssue.id, m.user_id);
            close();
          },
        })),
      ];
    }

    // Root page.
    const cmds: Cmd[] = [];
    const trimmed = query.trim();
    if (ctx.pid) {
      cmds.push({
        id: 'new-issue',
        title: trimmed ? `Create issue “${trimmed}”` : 'Create issue…',
        group: 'Actions',
        keywords: 'new add',
        icon: <PlusGlyph />,
        hint: 'C',
        run: () => {
          if (trimmed) {
            ctx.onCreateIssue(trimmed);
            close();
          } else {
            // No title typed yet — keep the palette open as a quick-capture box.
            setQuery('');
            inputRef.current?.focus();
          }
        },
      });
      if (ctx.onBrainDump) {
        cmds.push({
          id: 'ai-brain-dump',
          title: 'Brain-dump to issues…',
          group: 'AI',
          keywords: 'ai claude generate paste note triage capture',
          icon: <SparkGlyph />,
          run: () => {
            ctx.onBrainDump?.();
            close();
          },
        });
      }
      if (ctx.onRiskReview) {
        cmds.push({
          id: 'ai-risk',
          title: "What's at risk?",
          group: 'AI',
          keywords: 'ai claude summary slipping risk review status',
          icon: <SparkGlyph />,
          run: () => {
            ctx.onRiskReview?.();
            close();
          },
        });
      }
    }

    if (ctx.focusIssue) {
      const fi = ctx.focusIssue;
      cmds.push(
        {
          id: 'open-issue',
          title: `Open “${truncate(fi.title)}”`,
          group: 'Issue',
          icon: <StatusIcon status={fi.status} />,
          run: () => {
            ctx.onOpenIssue(fi.id);
            close();
          },
        },
        {
          id: 'go-status',
          title: 'Set status →',
          group: 'Issue',
          icon: <StatusIcon status={fi.status} />,
          run: () => goPage('status'),
        },
        {
          id: 'go-priority',
          title: 'Set priority →',
          group: 'Issue',
          icon: <PriorityIcon priority={fi.priority} />,
          run: () => goPage('priority'),
        },
        { id: 'go-assignee', title: 'Assign →', group: 'Issue', run: () => goPage('assignee') },
      );
    }

    for (const p of ctx.projects) {
      cmds.push({
        id: `goto-${p.id}`,
        title: p.name,
        group: 'Go to project',
        keywords: 'navigate open',
        icon: <span className="h-1.5 w-1.5 rounded-full bg-ash-500" />,
        run: () => {
          navigate({ to: '/w/$wid/p/$pid', params: { wid: ctx.wid!, pid: p.id } });
          close();
        },
      });
    }

    cmds.push({
      id: 'help',
      title: 'Keyboard shortcuts',
      group: 'Help',
      keywords: 'keys cheatsheet ?',
      hint: '?',
      run: () => {
        close();
        setHelpOpen(true);
      },
    });

    return cmds;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [page, query, ctx]);

  function goPage(p: Page) {
    setPage(p);
    setQuery('');
    setActive(0);
    requestAnimationFrame(() => inputRef.current?.focus());
  }

  const ranked = useMemo(() => {
    const q = query.trim();
    // On the root page, the "create issue" command should never be filtered out
    // — its label is the query itself. Keep it pinned, rank the rest.
    const scored = commands
      .map((c) => ({ c, score: q ? fuzzyScore(q, `${c.title} ${c.keywords ?? ''}`) : 1 }))
      .filter(({ c, score }) => score > 0 || c.id === 'new-issue');
    scored.sort((a, b) => b.score - a.score);
    return scored.map((s) => s.c);
  }, [commands, query]);

  useEffect(() => setActive(0), [query, page]);

  if (!paletteOpen) return null;

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setActive((a) => Math.min(a + 1, ranked.length - 1));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setActive((a) => Math.max(a - 1, 0));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      ranked[active]?.run();
    } else if (e.key === 'Backspace' && query === '' && page !== 'root') {
      e.preventDefault();
      setPage('root');
    }
  };

  // Group adjacent commands under their group heading.
  const groups: { name: string; items: { c: Cmd; index: number }[] }[] = [];
  ranked.forEach((c, index) => {
    const last = groups[groups.length - 1];
    if (last && last.name === c.group) last.items.push({ c, index });
    else groups.push({ name: c.group, items: [{ c, index }] });
  });

  const placeholder = page === 'root' ? 'Type a command or search…' : `Choose ${page}…`;

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center px-4 pt-[12vh]">
      <div
        className="absolute inset-0 bg-iron-950/70 backdrop-blur-sm animate-fade-in"
        aria-hidden
      />
      <div
        ref={ref}
        role="dialog"
        aria-label="Command palette"
        className="relative w-full max-w-[560px] overflow-hidden rounded-xl border border-iron-700 bg-iron-850 shadow-panel animate-scale-in"
        onKeyDown={onKeyDown}
      >
        <div className="flex items-center gap-2.5 border-b border-iron-750 px-4">
          <span className="font-mono text-ember" aria-hidden>
            ▸
          </span>
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={placeholder}
            className="h-12 flex-1 bg-transparent text-md text-ash-100 placeholder:text-ash-500 focus:outline-none"
            aria-label="Command"
          />
          {page !== 'root' && (
            <button
              type="button"
              onClick={() => setPage('root')}
              className="rounded border border-iron-700 px-1.5 py-0.5 text-2xs text-ash-400 hover:text-ash-200"
            >
              esc back
            </button>
          )}
        </div>

        <div className="max-h-[52vh] overflow-y-auto p-1.5">
          {ranked.length === 0 && (
            <p className="px-3 py-6 text-center text-sm text-ash-500">No matching commands.</p>
          )}
          {groups.map((g) => (
            <div key={g.name} className="mb-1">
              <div className="eyebrow px-2.5 py-1.5">{g.name}</div>
              {g.items.map(({ c, index }) => (
                <button
                  key={c.id}
                  type="button"
                  onMouseMove={() => setActive(index)}
                  onClick={() => c.run()}
                  className={`flex w-full items-center gap-3 rounded-lg px-2.5 py-2 text-left text-base ${
                    index === active ? 'bg-iron-700 text-ash-100' : 'text-ash-200'
                  }`}
                >
                  <span className="flex w-4 shrink-0 justify-center text-ash-400">{c.icon}</span>
                  <span className="flex-1 truncate">{c.title}</span>
                  {c.hint && <kbd className="kbd">{c.hint}</kbd>}
                </button>
              ))}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function truncate(s: string, n = 36) {
  return s.length > n ? `${s.slice(0, n)}…` : s;
}

function PlusGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
      <path
        d="M7 2.5 V11.5 M2.5 7 H11.5"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
      />
    </svg>
  );
}

function SparkGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" className="text-ember" aria-hidden>
      <path d="M8 1.5l1.3 3.7 3.7 1.3-3.7 1.3L8 11.5 6.7 7.8 3 6.5l3.7-1.3z" fill="currentColor" />
    </svg>
  );
}
