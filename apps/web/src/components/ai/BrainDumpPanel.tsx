/**
 * Brain-dump → issues. A centered overlay where the user pastes (or speaks) a
 * messy note; the AI layer returns proposed issues server-side, and they land in
 * an editable review list. Nothing is created until the user commits — they can
 * tweak titles, priorities, and labels, and exclude any proposal first.
 */
import { useMemo, useRef, useState } from 'react';
import type { AiProvider, IssuePriority, Label, ProposedIssue } from '@forge/shared';
import { useBrainDump, useCreateIssue, useLabels } from '../../lib/queries';
import { PRIORITY_LABEL, PRIORITY_ORDER } from '../../lib/meta';
import { PriorityIcon } from '../icons';
import { Button, useDismiss } from '../ui';
import { AiBadge } from './AiBadge';

const EXAMPLE =
  'need to ship auth this week, the login page is broken, and we should add password reset, also the deploy script keeps failing';

/** A proposal plus the local edits/inclusion the user makes in review. */
interface Draft extends ProposedIssue {
  include: boolean;
}

export function BrainDumpPanel({ wid, pid, onClose }: { wid: string; pid: string; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useDismiss(ref, onClose);
  const { data: labels } = useLabels(wid);
  const brainDump = useBrainDump(wid, pid);
  const createIssue = useCreateIssue(wid, pid);

  const [text, setText] = useState('');
  const [drafts, setDrafts] = useState<Draft[] | null>(null);
  const [provider, setProvider] = useState<AiProvider>('mock');
  const [committing, setCommitting] = useState(false);

  async function generate() {
    const res = await brainDump.mutateAsync(text.trim());
    setProvider(res.provider);
    setDrafts(res.issues.map((i) => ({ ...i, include: true })));
  }

  function patchDraft(idx: number, patch: Partial<Draft>) {
    setDrafts((d) => d?.map((draft, i) => (i === idx ? { ...draft, ...patch } : draft)) ?? null);
  }

  async function commit() {
    if (!drafts) return;
    setCommitting(true);
    const labelId = labelLookup(labels);
    try {
      // Create in array order so an issue's dependencies already exist; record
      // them as a note (the relational model has no dependency edges yet).
      for (let i = 0; i < drafts.length; i += 1) {
        const d = drafts[i]!;
        if (!d.include) continue;
        const deps = d.depends_on
          .map((j) => drafts[j])
          .filter((x): x is Draft => !!x && x.include)
          .map((x) => x.title);
        const description =
          deps.length > 0 ? `${d.description}\n\n_Depends on: ${deps.join(', ')}._` : d.description;
        const label_ids = d.labels.map((n) => labelId.get(n)).filter((x): x is string => !!x);
        await createIssue.mutateAsync({ title: d.title, description, priority: d.priority, label_ids });
      }
      onClose();
    } finally {
      setCommitting(false);
    }
  }

  const includedCount = drafts?.filter((d) => d.include).length ?? 0;

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center px-4 pt-[10vh]">
      <div className="absolute inset-0 bg-iron-950/70 backdrop-blur-sm animate-fade-in" aria-hidden />
      <div
        ref={ref}
        role="dialog"
        aria-label="Brain-dump to issues"
        className="relative flex max-h-[80vh] w-full max-w-[680px] flex-col overflow-hidden rounded-xl border border-iron-700 bg-iron-850 shadow-panel animate-scale-in"
      >
        <header className="flex items-center gap-2.5 border-b border-iron-750 px-4 py-3">
          <SparkIcon />
          <h2 className="text-md font-semibold text-ash-100">Brain-dump → issues</h2>
          <AiBadge provider={provider} className="ml-1" />
          <button
            type="button"
            onClick={onClose}
            className="ml-auto rounded p-1 text-ash-400 hover:bg-iron-800 hover:text-ash-100"
            aria-label="Close"
          >
            ✕
          </button>
        </header>

        {!drafts ? (
          <div className="flex flex-col gap-3 p-4">
            <p className="text-sm text-ash-400">
              Paste a messy note — everything you need to do. AI turns it into discrete issues
              with suggested priorities, labels, and dependencies for you to review.
            </p>
            <textarea
              autoFocus
              value={text}
              rows={5}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && text.trim()) generate();
              }}
              placeholder="e.g. need to ship auth this week, the login page is broken…"
              className="w-full resize-y rounded-md border border-iron-600 bg-iron-900 px-3 py-2 text-base text-ash-100 placeholder:text-ash-500 focus:border-ember/50"
            />
            <div className="flex items-center gap-2">
              <Button
                variant="primary"
                onClick={generate}
                loading={brainDump.isPending}
                disabled={!text.trim()}
              >
                Generate issues
              </Button>
              <Button variant="ghost" onClick={() => setText(EXAMPLE)} disabled={brainDump.isPending}>
                Use example
              </Button>
              <span className="ml-auto text-2xs text-ash-600">⌘↵ to generate</span>
            </div>
            {brainDump.isError && (
              <p className="text-sm text-heat-urgent">
                Couldn't generate issues. {(brainDump.error as Error)?.message ?? ''}
              </p>
            )}
          </div>
        ) : (
          <>
            <div className="min-h-0 flex-1 overflow-y-auto p-3">
              <div className="mb-2 flex items-center justify-between px-1">
                <p className="text-sm text-ash-400">
                  {drafts.length} proposed {drafts.length === 1 ? 'issue' : 'issues'} — review and edit
                  before creating.
                </p>
                <button
                  type="button"
                  onClick={() => {
                    setDrafts(null);
                    setText('');
                  }}
                  className="text-2xs text-ash-500 hover:text-ash-300"
                >
                  ← start over
                </button>
              </div>
              <ul className="space-y-2">
                {drafts.map((d, idx) => (
                  <DraftRow
                    key={idx}
                    draft={d}
                    index={idx}
                    labels={labels ?? []}
                    onChange={(patch) => patchDraft(idx, patch)}
                  />
                ))}
              </ul>
            </div>
            <footer className="flex items-center gap-2 border-t border-iron-750 px-4 py-3">
              <Button
                variant="primary"
                onClick={commit}
                loading={committing}
                disabled={includedCount === 0}
              >
                Create {includedCount} {includedCount === 1 ? 'issue' : 'issues'}
              </Button>
              <Button variant="ghost" onClick={onClose} disabled={committing}>
                Cancel
              </Button>
            </footer>
          </>
        )}
      </div>
    </div>
  );
}

function DraftRow({
  draft,
  index,
  labels,
  onChange,
}: {
  draft: Draft;
  index: number;
  labels: Label[];
  onChange: (patch: Partial<Draft>) => void;
}) {
  const known = useMemo(() => new Map(labels.map((l) => [l.name, l])), [labels]);
  return (
    <li
      className={`rounded-lg border px-3 py-2.5 transition-colors ${
        draft.include ? 'border-iron-700 bg-iron-900' : 'border-iron-800 bg-iron-850 opacity-55'
      }`}
    >
      <div className="flex items-start gap-2.5">
        <input
          type="checkbox"
          checked={draft.include}
          onChange={(e) => onChange({ include: e.target.checked })}
          className="mt-1.5 h-3.5 w-3.5 accent-ember"
          aria-label={draft.include ? 'Exclude this issue' : 'Include this issue'}
        />
        <div className="min-w-0 flex-1">
          <input
            value={draft.title}
            onChange={(e) => onChange({ title: e.target.value })}
            className="w-full bg-transparent text-base font-medium text-ash-100 focus:outline-none"
          />
          {draft.description && (
            <p className="mt-0.5 line-clamp-2 text-sm text-ash-500">{draft.description}</p>
          )}
          <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
            <label className="flex items-center gap-1 rounded-md border border-iron-700 bg-iron-850 pl-1.5 pr-1 text-2xs text-ash-300">
              <PriorityIcon priority={draft.priority} />
              <select
                value={draft.priority}
                onChange={(e) => onChange({ priority: e.target.value as IssuePriority })}
                className="bg-transparent py-0.5 text-2xs text-ash-200 focus:outline-none"
                aria-label="Priority"
              >
                {PRIORITY_ORDER.map((p) => (
                  <option key={p} value={p} className="bg-iron-850">
                    {PRIORITY_LABEL[p]}
                  </option>
                ))}
              </select>
            </label>
            {draft.labels.map((name) => {
              const known_ = known.get(name);
              return (
                <span
                  key={name}
                  className="flex items-center gap-1 rounded-full border border-iron-700 bg-iron-850 px-2 py-0.5 text-2xs text-ash-200"
                  title={known_ ? 'Existing label' : 'New label suggestion (won’t be applied yet)'}
                >
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ background: known_?.color ?? '#6b7280' }}
                  />
                  {name}
                  {!known_ && <span className="text-ash-600">?</span>}
                </span>
              );
            })}
            {draft.depends_on.length > 0 && (
              <span className="rounded-full border border-dashed border-ember/40 px-2 py-0.5 text-2xs text-ember">
                depends on #{draft.depends_on.map((i) => i + 1).join(', #')}
              </span>
            )}
            <span className="ml-auto font-mono text-2xs text-ash-600">#{index + 1}</span>
          </div>
        </div>
      </div>
    </li>
  );
}

function labelLookup(labels: Label[] | undefined): Map<string, string> {
  const m = new Map<string, string>();
  for (const l of labels ?? []) m.set(l.name, l.id);
  return m;
}

function SparkIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" className="text-ember" aria-hidden>
      <path
        d="M8 1.5l1.3 3.7 3.7 1.3-3.7 1.3L8 11.5 6.7 7.8 3 6.5l3.7-1.3z"
        fill="currentColor"
        opacity="0.9"
      />
    </svg>
  );
}
