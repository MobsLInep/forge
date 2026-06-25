/**
 * The issue detail panel — a right-side overlay that composes over both the
 * list and board. Title and description are editable in place (description in
 * Markdown), properties (status / priority / assignee / labels) use the same
 * inline editors as the views, and there's a comment thread with a composer.
 * Everything writes through the optimistic mutations, so edits reflect instantly
 * in the list/board behind it.
 */
import { useEffect, useRef, useState } from 'react';
import type { Issue, Label, WorkspaceMember } from '@forge/shared';
import {
  buildRefMap,
  memberLookup,
  useComments,
  useCreateComment,
  useDeleteComment,
  useDeleteIssue,
  useIssues,
  useLabels,
  useMembers,
  useSetIssueLabels,
  useUpdateIssue,
} from '../lib/queries';
import { issueRef, relativeTime, PRIORITY_LABEL } from '../lib/meta';
import { useAuth } from '../lib/auth';
import { extractMentions, isDesktop, notifyDesktop } from '../lib/desktop';
import { Markdown } from './Markdown';
import { AssigneePicker, LabelPicker, PriorityPicker, StatusPicker } from './pickers';
import { Avatar, Button, useDismiss } from './ui';
import { TriageChips } from './ai/TriageChips';

export function IssueDetail({
  wid,
  pid,
  issueId,
  onClose,
}: {
  wid: string;
  pid: string;
  issueId: string;
  onClose: () => void;
}) {
  const { data: issues } = useIssues(wid, pid);
  const { data: members } = useMembers(wid);
  const { data: labels } = useLabels(wid);
  const update = useUpdateIssue(wid, pid);
  const setLabels = useSetIssueLabels(wid, pid);
  const del = useDeleteIssue(wid, pid);
  const panelRef = useRef<HTMLElement>(null);
  useDismiss(panelRef, onClose);

  const issue = issues?.find((i) => i.id === issueId);
  const refSeq = issues ? (buildRefMap(issues).get(issueId) ?? 0) : 0;

  if (!issue) return null;

  const patch = (p: Partial<Issue>) =>
    update.mutate({
      id: issue.id,
      patch: {
        status: p.status,
        priority: p.priority,
        assignee_id: p.assignee_id,
        title: p.title,
        description: p.description,
      },
    });

  function onDelete() {
    if (!window.confirm('Delete this issue? This cannot be undone.')) return;
    del.mutate(issueId);
    onClose();
  }

  return (
    <div className="absolute inset-0 z-30 flex justify-end">
      <div className="absolute inset-0 bg-iron-950/40 animate-fade-in" aria-hidden />
      <aside
        ref={panelRef}
        role="dialog"
        aria-label={`Issue ${issueRef(refSeq)}`}
        className="relative flex h-full w-full max-w-[460px] flex-col border-l border-iron-800 bg-iron-900 shadow-panel animate-slide-in"
      >
        <header className="flex items-center justify-between border-b border-iron-800 px-4 py-2.5">
          <div className="flex items-center gap-2">
            <span className="font-mono text-2xs text-ash-500">{issueRef(refSeq)}</span>
            <StatusPicker status={issue.status} withLabel onChange={(s) => patch({ status: s })} />
          </div>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={onDelete}
              aria-label="Delete issue"
              title="Delete issue"
              className="rounded p-1.5 text-ash-500 hover:bg-iron-800 hover:text-heat-urgent"
            >
              <TrashIcon />
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label="Close"
              className="rounded p-1.5 text-ash-400 hover:bg-iron-800 hover:text-ash-100"
            >
              <CloseIcon />
            </button>
          </div>
        </header>

        <div className="min-h-0 flex-1 overflow-y-auto">
          <div className="px-5 py-4">
            <TitleEditor key={issue.id} title={issue.title} onSave={(t) => patch({ title: t })} />

            <dl className="mt-4 space-y-1 border-y border-iron-800 py-3">
              <Prop label="Priority">
                <PriorityPicker
                  priority={issue.priority}
                  withLabel
                  onChange={(p) => patch({ priority: p })}
                />
                <span className="sr-only">{PRIORITY_LABEL[issue.priority]}</span>
              </Prop>
              <Prop label="Assignee">
                <AssigneePicker
                  assigneeId={issue.assignee_id}
                  members={members ?? []}
                  withLabel
                  onChange={(id) => patch({ assignee_id: id })}
                />
              </Prop>
              <Prop label="Labels">
                <IssueLabels
                  issue={issue}
                  labels={labels ?? []}
                  onToggle={(id) => {
                    const next = issue.label_ids.includes(id)
                      ? issue.label_ids.filter((x) => x !== id)
                      : [...issue.label_ids, id];
                    setLabels.mutate({ id: issue.id, labelIds: next });
                  }}
                />
              </Prop>
            </dl>

            <TriageChips
              wid={wid}
              pid={pid}
              issue={issue}
              members={members ?? []}
              labels={labels ?? []}
              onPriority={(p) => patch({ priority: p })}
              onAssignee={(id) => patch({ assignee_id: id })}
              onAddLabel={(id) => {
                if (!issue.label_ids.includes(id)) {
                  setLabels.mutate({ id: issue.id, labelIds: [...issue.label_ids, id] });
                }
              }}
            />

            <DescriptionEditor
              key={`${issue.id}-desc`}
              description={issue.description}
              onSave={(d) => patch({ description: d })}
            />
          </div>

          <Comments wid={wid} pid={pid} issueId={issueId} members={members ?? []} />
        </div>
      </aside>
    </div>
  );
}

function Prop({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center gap-3 px-0.5 py-1">
      <dt className="w-20 shrink-0 text-sm text-ash-500">{label}</dt>
      <dd className="flex min-w-0 flex-wrap items-center gap-1.5">{children}</dd>
    </div>
  );
}

function IssueLabels({
  issue,
  labels,
  onToggle,
}: {
  issue: Issue;
  labels: Label[];
  onToggle: (id: string) => void;
}) {
  const attached = labels.filter((l) => issue.label_ids.includes(l.id));
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {attached.map((l) => (
        <span
          key={l.id}
          className="flex items-center gap-1 rounded-full border border-iron-700 bg-iron-850 px-2 py-0.5 text-2xs text-ash-200"
        >
          <span className="h-1.5 w-1.5 rounded-full" style={{ background: l.color }} />
          {l.name}
        </span>
      ))}
      <LabelPicker labelIds={issue.label_ids} labels={labels} onToggle={onToggle} align="left">
        <span className="rounded-full border border-dashed border-iron-600 px-2 py-0.5 text-2xs text-ash-400 hover:text-ash-200">
          + Label
        </span>
      </LabelPicker>
    </div>
  );
}

function TitleEditor({ title, onSave }: { title: string; onSave: (t: string) => void }) {
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState(title);
  useEffect(() => setValue(title), [title]);

  if (editing) {
    return (
      <textarea
        autoFocus
        value={value}
        rows={2}
        onChange={(e) => setValue(e.target.value)}
        onBlur={() => {
          setEditing(false);
          if (value.trim() && value !== title) onSave(value.trim());
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            (e.target as HTMLTextAreaElement).blur();
          }
          if (e.key === 'Escape') {
            setValue(title);
            setEditing(false);
          }
        }}
        className="w-full resize-none rounded-md border border-iron-600 bg-iron-850 px-2 py-1 text-lg font-semibold text-ash-100"
      />
    );
  }
  return (
    <h1
      onClick={() => setEditing(true)}
      className="cursor-text text-lg font-semibold leading-snug text-ash-100"
      title="Click to edit"
    >
      {title}
    </h1>
  );
}

function DescriptionEditor({
  description,
  onSave,
}: {
  description: string | null;
  onSave: (d: string | null) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState(description ?? '');
  useEffect(() => setValue(description ?? ''), [description]);

  if (editing) {
    return (
      <div className="mt-4">
        <textarea
          autoFocus
          value={value}
          rows={8}
          onChange={(e) => setValue(e.target.value)}
          placeholder="Add a description… Markdown supported."
          className="w-full resize-y rounded-md border border-iron-600 bg-iron-850 px-3 py-2 font-mono text-sm text-ash-100 placeholder:text-ash-500"
        />
        <div className="mt-2 flex gap-2">
          <Button
            variant="primary"
            className="h-7 px-2.5"
            onClick={() => {
              setEditing(false);
              const trimmed = value.trim();
              onSave(trimmed.length ? trimmed : null);
            }}
          >
            Save
          </Button>
          <Button
            variant="ghost"
            className="h-7 px-2.5"
            onClick={() => {
              setValue(description ?? '');
              setEditing(false);
            }}
          >
            Cancel
          </Button>
        </div>
      </div>
    );
  }

  return (
    <div className="mt-4">
      {description ? (
        <div onClick={() => setEditing(true)} className="cursor-text" title="Click to edit">
          <Markdown source={description} />
        </div>
      ) : (
        <button
          type="button"
          onClick={() => setEditing(true)}
          className="text-sm text-ash-500 hover:text-ash-300"
        >
          Add a description…
        </button>
      )}
    </div>
  );
}

function Comments({
  wid,
  pid,
  issueId,
  members,
}: {
  wid: string;
  pid: string;
  issueId: string;
  members: WorkspaceMember[];
}) {
  const { data: comments } = useComments(wid, pid, issueId);
  const create = useCreateComment(wid, pid, issueId);
  const remove = useDeleteComment(wid, pid, issueId);
  const byId = memberLookup(members);
  const [body, setBody] = useState('');
  const { user } = useAuth();

  // Native desktop notification when a newly-arrived comment @mentions me.
  // Diff comment ids across renders; skip the first load and my own comments.
  const seenComments = useRef<Set<string> | null>(null);
  useEffect(() => {
    if (!isDesktop() || !user || !comments) return;
    const prev = seenComments.current;
    seenComments.current = new Set(comments.map((c) => c.id));
    if (!prev) return;
    const myName = members.find((m) => m.user_id === user.id)?.name ?? user.name;
    for (const c of comments) {
      if (prev.has(c.id) || c.author_id === user.id) continue;
      if (extractMentions(c.body, [myName]).length > 0) {
        const author = byId.get(c.author_id)?.name ?? 'Someone';
        void notifyDesktop(`${author} mentioned you`, c.body.slice(0, 120));
      }
    }
  }, [comments, user, members, byId]);

  function submit() {
    const trimmed = body.trim();
    if (!trimmed) return;
    create.mutate(trimmed);
    setBody('');
  }

  return (
    <section className="border-t border-iron-800 px-5 py-4">
      <h2 className="eyebrow mb-3">Activity{comments?.length ? ` · ${comments.length}` : ''}</h2>
      <ul className="space-y-3">
        {comments?.map((c) => {
          const author = byId.get(c.author_id);
          return (
            <li key={c.id} className="group flex gap-2.5">
              <Avatar name={author?.name ?? 'Unknown'} url={author?.avatar_url} size={24} />
              <div className="min-w-0 flex-1">
                <div className="flex items-baseline gap-2">
                  <span className="text-sm font-medium text-ash-200">
                    {author?.name ?? 'Unknown'}
                  </span>
                  <span className="font-mono text-2xs text-ash-600">
                    {relativeTime(c.created_at)}
                  </span>
                  <button
                    type="button"
                    onClick={() => remove.mutate(c.id)}
                    className="ml-auto text-2xs text-ash-600 opacity-0 transition-opacity hover:text-heat-urgent group-hover:opacity-100"
                  >
                    Delete
                  </button>
                </div>
                <div className="mt-0.5 text-sm text-ash-300">
                  <Markdown source={c.body} />
                </div>
              </div>
            </li>
          );
        })}
        {comments?.length === 0 && (
          <li className="text-sm text-ash-500">No activity yet. Start the thread.</li>
        )}
      </ul>

      <div className="mt-4">
        <textarea
          value={body}
          rows={2}
          onChange={(e) => setBody(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) submit();
          }}
          placeholder="Leave a comment…  (⌘↵ to send)"
          className="w-full resize-y rounded-md border border-iron-700 bg-iron-850 px-3 py-2 text-sm text-ash-100 placeholder:text-ash-500"
        />
        <div className="mt-2 flex justify-end">
          <Button variant="primary" className="h-7 px-3" onClick={submit} disabled={!body.trim()}>
            Comment
          </Button>
        </div>
      </div>
    </section>
  );
}

function TrashIcon() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.3"
      aria-hidden
    >
      <path
        d="M3 4.5h10M6.5 4V3a1 1 0 0 1 1-1h1a1 1 0 0 1 1 1v1M5 4.5l.5 8a1 1 0 0 0 1 .95h3a1 1 0 0 0 1-.95l.5-8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function CloseIcon() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      aria-hidden
    >
      <path d="M4 4l8 8M12 4l-8 8" strokeLinecap="round" />
    </svg>
  );
}
