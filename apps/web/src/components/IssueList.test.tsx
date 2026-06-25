import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import type { Issue, Label, WorkspaceMember } from '@forge/shared';
import { IssueList } from './IssueList';

const members: WorkspaceMember[] = [
  {
    user_id: 'u1',
    email: 'a@b.c',
    name: 'Ada Vance',
    avatar_url: null,
    role: 'member',
    created_at: '2026-01-01T00:00:00Z',
  },
];
const labels: Label[] = [
  { id: 'l1', workspace_id: 'w1', name: 'bug', color: '#f00', created_at: '2026-01-01T00:00:00Z' },
];

function issue(over: Partial<Issue> = {}): Issue {
  return {
    id: 'i1',
    project_id: 'p1',
    number: 1,
    title: 'Reduce cold-start time',
    description: null,
    status: 'todo',
    priority: 'high',
    assignee_id: 'u1',
    created_by: 'u1',
    order_key: 'a0',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    label_ids: ['l1'],
    ...over,
  };
}

const refs = new Map([['i1', 7]]);

function setup(props: Partial<Parameters<typeof IssueList>[0]> = {}) {
  const onOpen = vi.fn();
  const onPatch = vi.fn();
  const setEditing = vi.fn();
  render(
    <IssueList
      issues={[issue()]}
      refs={refs}
      members={members}
      labels={labels}
      selectedId={null}
      onOpen={onOpen}
      onPatch={onPatch}
      editing={null}
      setEditing={setEditing}
      {...props}
    />,
  );
  return { onOpen, onPatch, setEditing };
}

describe('IssueList', () => {
  it('renders the issue with its ref and label', () => {
    setup();
    expect(screen.getByText('Reduce cold-start time')).toBeDefined();
    expect(screen.getByText('FRG-7')).toBeDefined();
    expect(screen.getByText('bug')).toBeDefined();
  });

  it('opens the issue when the row is clicked', () => {
    const { onOpen } = setup();
    fireEvent.click(screen.getByText('Reduce cold-start time'));
    expect(onOpen).toHaveBeenCalledWith('i1');
  });

  it('requests the priority editor without opening the issue', () => {
    const { setEditing, onOpen } = setup();
    fireEvent.click(screen.getByLabelText('Priority: High'));
    expect(setEditing).toHaveBeenCalledWith({ id: 'i1', field: 'priority' });
    expect(onOpen).not.toHaveBeenCalled();
  });

  it('patches status when an option is chosen from the open editor', () => {
    const { onPatch } = setup({ editing: { id: 'i1', field: 'status' } });
    fireEvent.click(screen.getByRole('option', { name: 'Done' }));
    expect(onPatch).toHaveBeenCalledWith('i1', { status: 'done' });
  });
});
