/**
 * The workspace rail: brand, workspace switcher, project list, and the signed-in
 * user. Keyboard-first throughout, but fully clickable. New projects/workspaces
 * are created inline so you never leave the rail.
 */
import { useRef, useState } from 'react';
import { Link, useNavigate } from '@tanstack/react-router';
import type { Workspace } from '@forge/shared';
import { useAuth } from '../lib/auth';
import { useCreateProject, useCreateWorkspace, useProjects, useWorkspaces } from '../lib/queries';
import { Avatar, Logo, useDismiss } from './ui';

export function Sidebar({ wid, pid }: { wid: string | undefined; pid: string | undefined }) {
  const { data: workspaces } = useWorkspaces();
  const active = workspaces?.find((w) => w.id === wid) ?? workspaces?.[0];
  const { data: projects } = useProjects(active?.id);
  const navigate = useNavigate();

  return (
    <aside className="flex h-full w-[244px] shrink-0 flex-col border-r border-iron-800 bg-iron-900">
      <div className="flex h-12 items-center px-4">
        <Link to="/" className="rounded">
          <Logo className="text-[15px]" />
        </Link>
      </div>

      {active && <WorkspaceSwitcher active={active} workspaces={workspaces ?? []} />}

      <nav className="flex-1 overflow-y-auto px-2 py-3">
        <div className="mb-1.5 flex items-center justify-between px-2">
          <span className="eyebrow">Projects</span>
          {active && <NewProject wid={active.id} />}
        </div>
        <ul className="space-y-px">
          {projects?.map((p) => {
            const isActive = p.id === pid;
            return (
              <li key={p.id}>
                <button
                  type="button"
                  onClick={() =>
                    navigate({ to: '/w/$wid/p/$pid', params: { wid: active!.id, pid: p.id } })
                  }
                  className={`group flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-sm transition-colors ${
                    isActive
                      ? 'bg-iron-800 text-ash-100'
                      : 'text-ash-300 hover:bg-iron-850 hover:text-ash-100'
                  }`}
                >
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${isActive ? 'bg-ember' : 'bg-iron-500 group-hover:bg-ash-500'}`}
                  />
                  <span className="truncate">{p.name}</span>
                </button>
              </li>
            );
          })}
          {projects?.length === 0 && (
            <li className="px-2 py-2 text-sm text-ash-500">No projects yet.</li>
          )}
        </ul>
      </nav>

      <UserMenu />
    </aside>
  );
}

function WorkspaceSwitcher({ active, workspaces }: { active: Workspace; workspaces: Workspace[] }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const navigate = useNavigate();
  const createWorkspace = useCreateWorkspace();
  const { data: projects } = useProjects(active.id);
  useDismiss(ref, () => setOpen(false), open);

  async function onCreate() {
    const name = window.prompt('New workspace name');
    if (!name?.trim()) return;
    await createWorkspace.mutateAsync(name.trim());
    setOpen(false);
  }

  // Jump to a workspace's first project (or the workspace root).
  async function go(w: Workspace) {
    setOpen(false);
    if (w.id === active.id && projects?.[0]) {
      navigate({ to: '/w/$wid/p/$pid', params: { wid: w.id, pid: projects[0].id } });
    } else {
      navigate({ to: '/' });
    }
  }

  return (
    <div ref={ref} className="relative px-2">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-left hover:bg-iron-850"
      >
        <span className="flex h-6 w-6 items-center justify-center rounded bg-gradient-to-br from-ember to-ember-dim font-mono text-xs font-bold text-iron-950">
          {active.name[0]?.toUpperCase()}
        </span>
        <span className="flex-1 truncate text-sm font-medium text-ash-100">{active.name}</span>
        <ChevronUpDown />
      </button>
      {open && (
        <div className="absolute left-2 right-2 top-[calc(100%+2px)] z-30 overflow-hidden rounded-lg border border-iron-700 bg-iron-850 p-1 shadow-panel animate-scale-in">
          {workspaces.map((w) => (
            <button
              key={w.id}
              type="button"
              onClick={() => go(w)}
              className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm text-ash-200 hover:bg-iron-700"
            >
              <span className="flex h-5 w-5 items-center justify-center rounded bg-iron-700 font-mono text-2xs">
                {w.name[0]?.toUpperCase()}
              </span>
              <span className="flex-1 truncate">{w.name}</span>
              {w.id === active.id && <span className="text-ember">✓</span>}
            </button>
          ))}
          <div className="my-1 h-px bg-iron-750" />
          <button
            type="button"
            onClick={onCreate}
            className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm text-ash-300 hover:bg-iron-700 hover:text-ash-100"
          >
            <span className="flex h-5 w-5 items-center justify-center text-ash-400">+</span>
            New workspace
          </button>
        </div>
      )}
    </div>
  );
}

function NewProject({ wid }: { wid: string }) {
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState('');
  const create = useCreateProject(wid);
  const navigate = useNavigate();
  const ref = useRef<HTMLDivElement>(null);
  useDismiss(ref, () => setEditing(false), editing);

  async function submit() {
    const trimmed = name.trim();
    if (!trimmed) return setEditing(false);
    const p = await create.mutateAsync({ name: trimmed });
    setName('');
    setEditing(false);
    navigate({ to: '/w/$wid/p/$pid', params: { wid, pid: p.id } });
  }

  if (!editing) {
    return (
      <button
        type="button"
        aria-label="New project"
        title="New project"
        onClick={() => setEditing(true)}
        className="flex h-5 w-5 items-center justify-center rounded text-ash-500 hover:bg-iron-800 hover:text-ash-200"
      >
        +
      </button>
    );
  }
  return (
    <div ref={ref} className="absolute left-2 right-2 top-9 z-30">
      <input
        autoFocus
        value={name}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') void submit();
          if (e.key === 'Escape') setEditing(false);
        }}
        placeholder="Project name…"
        className="h-8 w-full rounded-md border border-iron-600 bg-iron-850 px-2.5 text-base text-ash-100 placeholder:text-ash-500"
      />
    </div>
  );
}

function UserMenu() {
  const { user, logout } = useAuth();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useDismiss(ref, () => setOpen(false), open);
  if (!user) return null;
  return (
    <div ref={ref} className="relative border-t border-iron-800 p-2">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-left hover:bg-iron-850"
      >
        <Avatar name={user.name} url={user.avatar_url} size={22} />
        <span className="flex-1 truncate text-sm text-ash-200">{user.name}</span>
        <ChevronUpDown />
      </button>
      {open && (
        <div className="absolute bottom-[calc(100%+2px)] left-2 right-2 z-30 overflow-hidden rounded-lg border border-iron-700 bg-iron-850 p-1 shadow-panel animate-scale-in">
          <div className="px-2 py-1.5 text-xs text-ash-500">{user.email}</div>
          <div className="my-1 h-px bg-iron-750" />
          <button
            type="button"
            onClick={logout}
            className="w-full rounded-md px-2 py-1.5 text-left text-sm text-ash-200 hover:bg-iron-700"
          >
            Sign out
          </button>
        </div>
      )}
    </div>
  );
}

function ChevronUpDown() {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" className="shrink-0 text-ash-500" aria-hidden>
      <path
        d="M3.5 5 L6 2.5 L8.5 5 M3.5 7 L6 9.5 L8.5 7"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
