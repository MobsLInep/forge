/**
 * The board view. One column per status; cards within a column are ordered by
 * their fractional `order_key`. Drag a card to another column or position and
 * we resolve the drop to its two neighbours, hand them to the move mutation,
 * and let it compute the new key between them — a single-row reorder, optimistic
 * on screen. Native HTML5 drag-and-drop, so it works in the browser and the
 * Tauri webview without a DnD dependency.
 */
import { useState } from 'react';
import type { Issue, IssueStatus, Label, WorkspaceMember } from '@forge/shared';
import { BOARD_COLUMNS, STATUS_LABEL, issueRef, relativeTime } from '../lib/meta';
import type { Peer } from '../lib/collab';
import { StatusIcon } from './icons';
import { AssigneePicker, PriorityPicker } from './pickers';
import { Avatar } from './Presence';
import type { EditTarget } from './viewTypes';

export interface MoveArgs {
  id: string;
  prevId: string | null;
  nextId: string | null;
  status: IssueStatus;
}

interface BoardProps {
  issues: Issue[];
  refs: Map<string, number>;
  members: WorkspaceMember[];
  labels: Label[];
  selectedId: string | null;
  onOpen: (id: string) => void;
  onPatch: (id: string, patch: Partial<Issue>) => void;
  onMove: (args: MoveArgs) => void;
  editing: EditTarget;
  setEditing: (e: EditTarget) => void;
  /** Remote collaborators currently editing each issue (presence). */
  editingByIssue?: Record<string, Peer[]>;
}

type DropTarget = { status: IssueStatus; beforeId: string | null } | null;

export function Board(props: BoardProps) {
  const { issues, onMove } = props;
  const [dragId, setDragId] = useState<string | null>(null);
  const [drop, setDrop] = useState<DropTarget>(null);

  const byColumn = (status: IssueStatus) => issues.filter((i) => i.status === status);

  function commitDrop(status: IssueStatus) {
    if (!dragId || !drop) return reset();
    const others = byColumn(status).filter((i) => i.id !== dragId);
    let prevId: string | null;
    let nextId: string | null;
    if (drop.beforeId === null) {
      prevId = others.at(-1)?.id ?? null;
      nextId = null;
    } else {
      const idx = others.findIndex((i) => i.id === drop.beforeId);
      prevId = idx > 0 ? (others[idx - 1]?.id ?? null) : null;
      nextId = others[idx]?.id ?? null;
    }
    onMove({ id: dragId, prevId, nextId, status });
    reset();
  }

  function reset() {
    setDragId(null);
    setDrop(null);
  }

  const labelById = new Map(props.labels.map((l) => [l.id, l]));

  return (
    <div className="flex min-h-0 flex-1 gap-3 overflow-x-auto px-4 pb-4 pt-3">
      {BOARD_COLUMNS.map((status) => {
        const column = byColumn(status);
        const isDropEnd = drop?.status === status && drop.beforeId === null;
        return (
          <section
            key={status}
            className="flex w-[300px] shrink-0 flex-col rounded-xl border border-iron-800 bg-iron-900/60"
            onDragOver={(e) => {
              if (!dragId) return;
              e.preventDefault();
              // Default to "end of column" unless a card claims a closer slot.
              if (column.filter((i) => i.id !== dragId).length === 0)
                setDrop({ status, beforeId: null });
            }}
            onDrop={(e) => {
              e.preventDefault();
              commitDrop(status);
            }}
          >
            <header className="flex items-center gap-2 px-3 py-2.5">
              <StatusIcon status={status} />
              <span className="text-sm font-medium text-ash-200">{STATUS_LABEL[status]}</span>
              <span className="ml-0.5 rounded-full bg-iron-800 px-1.5 text-2xs text-ash-400">
                {column.length}
              </span>
            </header>

            <div className="flex min-h-[60px] flex-1 flex-col gap-2 overflow-y-auto px-2 pb-2">
              {column.map((issue, i) => {
                const nextId = column[i + 1]?.id ?? null;
                const showLine =
                  drop?.status === status && drop.beforeId === issue.id && dragId !== issue.id;
                return (
                  <div key={issue.id}>
                    {showLine && <DropLine />}
                    <BoardCard
                      issue={issue}
                      seq={props.refs.get(issue.id) ?? 0}
                      members={props.members}
                      labelById={labelById}
                      selected={issue.id === props.selectedId}
                      dragging={issue.id === dragId}
                      editedBy={props.editingByIssue?.[issue.id] ?? []}
                      onOpen={props.onOpen}
                      onPatch={props.onPatch}
                      editing={props.editing}
                      setEditing={props.setEditing}
                      onDragStart={() => setDragId(issue.id)}
                      onDragEnd={reset}
                      onDragOver={(before) => {
                        if (!dragId) return;
                        setDrop({ status, beforeId: before ? issue.id : (nextId ?? null) });
                      }}
                    />
                  </div>
                );
              })}
              {isDropEnd && column.some((i) => i.id !== dragId) && <DropLine />}
              {column.length === 0 && (
                <p className="px-2 py-6 text-center text-xs text-ash-600">No issues</p>
              )}
            </div>
          </section>
        );
      })}
    </div>
  );
}

function DropLine() {
  return <div className="mx-1 my-0.5 h-0.5 rounded-full bg-ember shadow-ember" aria-hidden />;
}

function BoardCard({
  issue,
  seq,
  members,
  labelById,
  selected,
  dragging,
  editedBy,
  onOpen,
  onPatch,
  editing,
  setEditing,
  onDragStart,
  onDragEnd,
  onDragOver,
}: {
  issue: Issue;
  seq: number;
  members: WorkspaceMember[];
  labelById: Map<string, Label>;
  selected: boolean;
  dragging: boolean;
  editedBy: Peer[];
  onOpen: (id: string) => void;
  onPatch: (id: string, patch: Partial<Issue>) => void;
  editing: EditTarget;
  setEditing: (e: EditTarget) => void;
  onDragStart: () => void;
  onDragEnd: () => void;
  onDragOver: (before: boolean) => void;
}) {
  const editFor = editing?.id === issue.id ? editing.field : null;
  const setField = (field: 'priority' | 'assignee') => (open: boolean) =>
    setEditing(open ? { id: issue.id, field } : null);

  return (
    <article
      data-issue-id={issue.id}
      data-selected={selected || undefined}
      draggable
      onDragStart={(e) => {
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', issue.id);
        onDragStart();
      }}
      onDragEnd={onDragEnd}
      onDragOver={(e) => {
        e.preventDefault();
        const rect = e.currentTarget.getBoundingClientRect();
        onDragOver(e.clientY < rect.top + rect.height / 2);
      }}
      onClick={() => onOpen(issue.id)}
      style={editedBy.length > 0 ? { boxShadow: `0 0 0 1.5px ${editedBy[0]!.user.color}` } : undefined}
      className={`cursor-pointer rounded-lg border bg-iron-850 p-2.5 transition-shadow ${
        selected ? 'border-ember/60 shadow-ember' : 'border-iron-750 hover:border-iron-600'
      } ${dragging ? 'opacity-40' : ''}`}
    >
      <div className="mb-1.5 flex items-center gap-2">
        <span className="font-mono text-2xs text-ash-500">{issueRef(seq)}</span>
        <span className="flex-1" />
        {editedBy.length > 0 && (
          <span className="flex -space-x-1" title={`Editing: ${editedBy.map((p) => p.user.name).join(', ')}`}>
            {editedBy.slice(0, 3).map((p) => (
              <Avatar key={p.clientId} name={p.user.name} color={p.user.color} size={16} />
            ))}
          </span>
        )}
        <PriorityPicker
          priority={issue.priority}
          onChange={(p) => onPatch(issue.id, { priority: p })}
          open={editFor === 'priority'}
          onOpenChange={setField('priority')}
          align="right"
        />
        <AssigneePicker
          assigneeId={issue.assignee_id}
          members={members}
          onChange={(id) => onPatch(issue.id, { assignee_id: id })}
          open={editFor === 'assignee'}
          onOpenChange={setField('assignee')}
          align="right"
        />
      </div>
      <p className="line-clamp-2 text-sm leading-snug text-ash-100">{issue.title}</p>
      {issue.label_ids.length > 0 && (
        <div className="mt-2 flex flex-wrap gap-1">
          {issue.label_ids.map((id) => {
            const l = labelById.get(id);
            if (!l) return null;
            return (
              <span
                key={id}
                className="flex items-center gap-1 rounded-full border border-iron-700 px-1.5 py-0.5 text-2xs text-ash-300"
              >
                <span className="h-1.5 w-1.5 rounded-full" style={{ background: l.color }} />
                {l.name}
              </span>
            );
          })}
        </div>
      )}
      <div className="mt-2 text-right font-mono text-2xs text-ash-600">
        {relativeTime(issue.updated_at)}
      </div>
    </article>
  );
}
