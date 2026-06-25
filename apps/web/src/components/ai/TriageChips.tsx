/**
 * Smart triage, inline on the issue detail panel. A single "Suggest" button asks
 * the AI layer (server-side) for a priority, labels, and the likeliest assignee, then
 * shows each as an accept/reject chip. Accepting applies the change through the
 * same optimistic mutations the rest of the panel uses; rejecting just dismisses
 * it. Suggestions are grounded server-side — labels and assignees always exist.
 */
import { useMemo, useState, type ReactNode } from 'react';
import type { Issue, IssuePriority, Label, WorkspaceMember } from '@forge/shared';
import { useTriage } from '../../lib/queries';
import { PRIORITY_LABEL } from '../../lib/meta';
import { PriorityIcon } from '../icons';
import { Avatar } from '../ui';
import { AiBadge } from './AiBadge';

export function TriageChips({
  wid,
  pid,
  issue,
  members,
  labels,
  onPriority,
  onAssignee,
  onAddLabel,
}: {
  wid: string;
  pid: string;
  issue: Issue;
  members: WorkspaceMember[];
  labels: Label[];
  onPriority: (p: IssuePriority) => void;
  onAssignee: (id: string | null) => void;
  onAddLabel: (id: string) => void;
}) {
  const triage = useTriage(wid, pid);
  const [dismissed, setDismissed] = useState<Set<string>>(new Set());
  const result = triage.data;

  const memberById = useMemo(() => new Map(members.map((m) => [m.user_id, m])), [members]);
  const labelByName = useMemo(() => new Map(labels.map((l) => [l.name, l])), [labels]);

  function run() {
    setDismissed(new Set());
    triage.mutate({ title: issue.title, description: issue.description ?? undefined });
  }
  const drop = (key: string) => setDismissed((s) => new Set(s).add(key));

  // Only surface suggestions that would actually change the issue.
  const chips = useMemo(() => {
    if (!result) return [];
    const out: { key: string; node: ReactNode; apply: () => void }[] = [];

    if (result.priority !== issue.priority) {
      out.push({
        key: 'priority',
        apply: () => onPriority(result.priority),
        node: (
          <>
            <PriorityIcon priority={result.priority} />
            <span>Priority: {PRIORITY_LABEL[result.priority]}</span>
          </>
        ),
      });
    }

    if (result.assignee_id && result.assignee_id !== issue.assignee_id) {
      const m = memberById.get(result.assignee_id);
      out.push({
        key: 'assignee',
        apply: () => onAssignee(result.assignee_id),
        node: (
          <>
            <Avatar name={m?.name ?? 'Member'} url={m?.avatar_url} size={14} />
            <span>Assign: {m?.name ?? 'member'}</span>
          </>
        ),
      });
    }

    for (const name of result.labels) {
      const l = labelByName.get(name);
      if (!l || issue.label_ids.includes(l.id)) continue;
      out.push({
        key: `label-${l.id}`,
        apply: () => onAddLabel(l.id),
        node: (
          <>
            <span className="h-1.5 w-1.5 rounded-full" style={{ background: l.color }} />
            <span>Label: {l.name}</span>
          </>
        ),
      });
    }

    return out.filter((c) => !dismissed.has(c.key));
  }, [result, issue, dismissed, memberById, labelByName, onPriority, onAssignee, onAddLabel]);

  return (
    <div className="mt-3 border-t border-iron-800 pt-3">
      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={run}
          disabled={triage.isPending}
          className="inline-flex items-center gap-1.5 rounded-md border border-ember/40 bg-ember/10 px-2 py-1 text-2xs font-medium text-ember hover:bg-ember/20 disabled:opacity-50"
        >
          <SparkIcon />
          {triage.isPending ? 'Thinking…' : result ? 'Re-run triage' : 'Suggest with AI'}
        </button>
        {result && <AiBadge provider={result.provider} />}
      </div>

      {result && (
        <>
          {chips.length > 0 ? (
            <ul className="mt-2 flex flex-wrap gap-1.5">
              {chips.map((c) => (
                <li
                  key={c.key}
                  className="flex items-center gap-1.5 rounded-full border border-iron-700 bg-iron-850 py-0.5 pl-2 pr-1 text-2xs text-ash-200"
                >
                  {c.node}
                  <button
                    type="button"
                    aria-label="Accept suggestion"
                    title="Accept"
                    onClick={() => {
                      c.apply();
                      drop(c.key);
                    }}
                    className="ml-0.5 grid h-4 w-4 place-items-center rounded-full text-heat-done hover:bg-iron-700"
                  >
                    ✓
                  </button>
                  <button
                    type="button"
                    aria-label="Reject suggestion"
                    title="Dismiss"
                    onClick={() => drop(c.key)}
                    className="grid h-4 w-4 place-items-center rounded-full text-ash-500 hover:bg-iron-700 hover:text-ash-200"
                  >
                    ✕
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="mt-2 text-2xs text-ash-500">
              {triage.isPending ? '' : 'No changes suggested — this issue already looks well-triaged.'}
            </p>
          )}
          {result.reasoning && <p className="mt-1.5 text-2xs italic text-ash-600">{result.reasoning}</p>}
        </>
      )}
      {triage.isError && (
        <p className="mt-2 text-2xs text-heat-urgent">Triage failed. Try again.</p>
      )}
    </div>
  );
}

function SparkIcon() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" aria-hidden>
      <path d="M8 1.5l1.3 3.7 3.7 1.3-3.7 1.3L8 11.5 6.7 7.8 3 6.5l3.7-1.3z" fill="currentColor" />
    </svg>
  );
}
