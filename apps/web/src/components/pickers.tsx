/**
 * Inline editors for an issue's status, priority, assignee and labels. Each is
 * a small trigger that opens an {@link OptionMenu}. They work two ways: click
 * the trigger, or let a parent drive `open`/`onOpenChange` so a keyboard
 * shortcut (s / p / a / l) can open the right editor on the selected issue.
 */
import { useState, type ReactNode } from 'react';
import type { IssuePriority, IssueStatus, Label, WorkspaceMember } from '@forge/shared';
import { OptionMenu, type Option } from './Menu';
import { PriorityIcon, StatusIcon } from './icons';
import { Avatar } from './ui';
import { PRIORITY_LABEL, PRIORITY_ORDER, STATUS_LABEL, STATUS_ORDER } from '../lib/meta';

function useOpen(open?: boolean, onOpenChange?: (v: boolean) => void) {
  const [internal, setInternal] = useState(false);
  const isOpen = open ?? internal;
  const set = (v: boolean) => (onOpenChange ? onOpenChange(v) : setInternal(v));
  return [isOpen, set] as const;
}

interface BaseProps {
  open?: boolean;
  onOpenChange?: (v: boolean) => void;
  align?: 'left' | 'right';
}

function TriggerShell({
  children,
  label,
  onClick,
}: {
  children: ReactNode;
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      className="inline-flex items-center gap-1.5 rounded px-1 py-0.5 text-ash-200 hover:bg-iron-700"
    >
      {children}
    </button>
  );
}

export function StatusPicker({
  status,
  onChange,
  withLabel = false,
  open,
  onOpenChange,
  align,
}: BaseProps & { status: IssueStatus; onChange: (s: IssueStatus) => void; withLabel?: boolean }) {
  const [isOpen, setOpen] = useOpen(open, onOpenChange);
  const options: Option[] = STATUS_ORDER.map((s) => ({
    id: s,
    label: STATUS_LABEL[s],
    icon: <StatusIcon status={s} />,
  }));
  return (
    <span className="relative inline-flex">
      <TriggerShell label={`Status: ${STATUS_LABEL[status]}`} onClick={() => setOpen(!isOpen)}>
        <StatusIcon status={status} />
        {withLabel && <span className="text-sm">{STATUS_LABEL[status]}</span>}
      </TriggerShell>
      {isOpen && (
        <OptionMenu
          options={options}
          selectedIds={[status]}
          align={align}
          onSelect={(id) => {
            onChange(id as IssueStatus);
            setOpen(false);
          }}
          onClose={() => setOpen(false)}
        />
      )}
    </span>
  );
}

export function PriorityPicker({
  priority,
  onChange,
  withLabel = false,
  open,
  onOpenChange,
  align,
}: BaseProps & {
  priority: IssuePriority;
  onChange: (p: IssuePriority) => void;
  withLabel?: boolean;
}) {
  const [isOpen, setOpen] = useOpen(open, onOpenChange);
  const options: Option[] = PRIORITY_ORDER.map((p) => ({
    id: p,
    label: PRIORITY_LABEL[p],
    icon: <PriorityIcon priority={p} />,
  }));
  return (
    <span className="relative inline-flex">
      <TriggerShell
        label={`Priority: ${PRIORITY_LABEL[priority]}`}
        onClick={() => setOpen(!isOpen)}
      >
        <PriorityIcon priority={priority} />
        {withLabel && <span className="text-sm">{PRIORITY_LABEL[priority]}</span>}
      </TriggerShell>
      {isOpen && (
        <OptionMenu
          options={options}
          selectedIds={[priority]}
          align={align}
          onSelect={(id) => {
            onChange(id as IssuePriority);
            setOpen(false);
          }}
          onClose={() => setOpen(false)}
        />
      )}
    </span>
  );
}

export function AssigneePicker({
  assigneeId,
  members,
  onChange,
  withLabel = false,
  open,
  onOpenChange,
  align,
}: BaseProps & {
  assigneeId: string | null;
  members: WorkspaceMember[];
  onChange: (id: string | null) => void;
  withLabel?: boolean;
}) {
  const [isOpen, setOpen] = useOpen(open, onOpenChange);
  const current = members.find((m) => m.user_id === assigneeId);
  const options: Option[] = [
    { id: '', label: 'Unassigned', icon: <UnassignedDot /> },
    ...members.map((m) => ({
      id: m.user_id,
      label: m.name,
      keywords: m.email,
      icon: <Avatar name={m.name} url={m.avatar_url} size={16} />,
    })),
  ];
  return (
    <span className="relative inline-flex">
      <TriggerShell
        label={current ? `Assignee: ${current.name}` : 'Assign'}
        onClick={() => setOpen(!isOpen)}
      >
        {current ? (
          <Avatar name={current.name} url={current.avatar_url} size={18} />
        ) : (
          <UnassignedDot />
        )}
        {withLabel && <span className="text-sm">{current ? current.name : 'Unassigned'}</span>}
      </TriggerShell>
      {isOpen && (
        <OptionMenu
          options={options}
          selectedIds={[assigneeId ?? '']}
          align={align}
          placeholder="Assign to…"
          onSelect={(id) => {
            onChange(id === '' ? null : id);
            setOpen(false);
          }}
          onClose={() => setOpen(false)}
        />
      )}
    </span>
  );
}

export function LabelPicker({
  labelIds,
  labels,
  onToggle,
  open,
  onOpenChange,
  align,
  children,
}: BaseProps & {
  labelIds: string[];
  labels: Label[];
  onToggle: (id: string) => void;
  children: ReactNode;
}) {
  const [isOpen, setOpen] = useOpen(open, onOpenChange);
  const options: Option[] = labels.map((l) => ({
    id: l.id,
    label: l.name,
    icon: <span className="h-2.5 w-2.5 rounded-[3px]" style={{ background: l.color }} />,
  }));
  return (
    <span className="relative inline-flex">
      <TriggerShell label="Labels" onClick={() => setOpen(!isOpen)}>
        {children}
      </TriggerShell>
      {isOpen && (
        <OptionMenu
          options={options}
          selectedIds={labelIds}
          align={align}
          placeholder="Filter labels…"
          onSelect={(id) => onToggle(id)}
          onClose={() => setOpen(false)}
        />
      )}
    </span>
  );
}

function UnassignedDot() {
  return (
    <span className="flex h-[18px] w-[18px] items-center justify-center rounded-full border border-dashed border-iron-500 text-ash-500">
      <svg width="9" height="9" viewBox="0 0 10 10" aria-hidden>
        <circle cx="5" cy="3.2" r="2" fill="currentColor" />
        <path d="M1 9 a4 4 0 0 1 8 0" fill="currentColor" />
      </svg>
    </span>
  );
}
