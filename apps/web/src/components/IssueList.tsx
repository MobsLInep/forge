/**
 * The dense list view. One issue per row: priority gauge, status glyph, ref,
 * title, labels, assignee, and last-updated. Status / priority / assignee are
 * inline-editable in place — by click or by keyboard (the parent drives which
 * editor is open via `editing`). Rows are pure and cheap so long lists stay
 * responsive.
 */
import type { Issue, Label, WorkspaceMember } from '@forge/shared';
import { issueRef, relativeTime } from '../lib/meta';
import { AssigneePicker, PriorityPicker, StatusPicker } from './pickers';
import type { EditTarget } from './viewTypes';

interface RowHandlers {
  onOpen: (id: string) => void;
  onPatch: (id: string, patch: Partial<Issue>) => void;
  editing: EditTarget;
  setEditing: (e: EditTarget) => void;
}

export function IssueList({
  issues,
  refs,
  members,
  labels,
  selectedId,
  ...handlers
}: RowHandlers & {
  issues: Issue[];
  refs: Map<string, number>;
  members: WorkspaceMember[];
  labels: Label[];
  selectedId: string | null;
}) {
  const labelById = new Map(labels.map((l) => [l.id, l]));
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      {issues.map((issue) => (
        <IssueRow
          key={issue.id}
          issue={issue}
          seq={refs.get(issue.id) ?? 0}
          members={members}
          labelById={labelById}
          selected={issue.id === selectedId}
          {...handlers}
        />
      ))}
    </div>
  );
}

function IssueRow({
  issue,
  seq,
  members,
  labelById,
  selected,
  onOpen,
  onPatch,
  editing,
  setEditing,
}: RowHandlers & {
  issue: Issue;
  seq: number;
  members: WorkspaceMember[];
  labelById: Map<string, Label>;
  selected: boolean;
}) {
  const assignee = members.find((m) => m.user_id === issue.assignee_id);
  const editFor = editing?.id === issue.id ? editing.field : null;
  const setField = (field: 'status' | 'priority' | 'assignee') => (open: boolean) =>
    setEditing(open ? { id: issue.id, field } : null);

  return (
    <div
      data-issue-id={issue.id}
      data-selected={selected || undefined}
      onClick={() => onOpen(issue.id)}
      className={`group relative flex h-10 cursor-pointer items-center gap-2.5 border-b border-iron-850 px-4 transition-colors ${
        selected ? 'bg-iron-850' : 'hover:bg-iron-850/60'
      }`}
    >
      {selected && <span className="absolute left-0 top-0 h-full w-0.5 bg-ember" aria-hidden />}
      <PriorityPicker
        priority={issue.priority}
        onChange={(p) => onPatch(issue.id, { priority: p })}
        open={editFor === 'priority'}
        onOpenChange={setField('priority')}
      />
      <StatusPicker
        status={issue.status}
        onChange={(s) => onPatch(issue.id, { status: s })}
        open={editFor === 'status'}
        onOpenChange={setField('status')}
      />
      <span className="w-14 shrink-0 font-mono text-2xs text-ash-500">{issueRef(seq)}</span>
      <span className="min-w-0 flex-1 truncate text-sm text-ash-100">{issue.title}</span>

      <div className="hidden items-center gap-1 sm:flex">
        {issue.label_ids.slice(0, 3).map((id) => {
          const l = labelById.get(id);
          if (!l) return null;
          return (
            <span
              key={id}
              className="flex items-center gap-1 rounded-full border border-iron-700 bg-iron-850 px-1.5 py-0.5 text-2xs text-ash-300"
            >
              <span className="h-1.5 w-1.5 rounded-full" style={{ background: l.color }} />
              {l.name}
            </span>
          );
        })}
      </div>

      <span className="hidden w-12 shrink-0 text-right font-mono text-2xs text-ash-600 md:inline">
        {relativeTime(issue.updated_at)}
      </span>

      <AssigneePicker
        assigneeId={issue.assignee_id}
        members={members}
        onChange={(id) => onPatch(issue.id, { assignee_id: id })}
        open={editFor === 'assignee'}
        onOpenChange={setField('assignee')}
        align="right"
      />
      {!assignee && <span className="sr-only">Unassigned</span>}
    </div>
  );
}
