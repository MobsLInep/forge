/**
 * The authed entry points:
 *  - AuthedRoot: the auth gate + UI providers + app frame for every signed-in
 *    route.
 *  - AppRoot: the index — sends you to your first project, or to onboarding if
 *    there's nothing to open yet.
 *  - Onboarding: a focused first-run card to name a workspace, then a project.
 */
import { useState, type ReactNode } from 'react';
import { Navigate } from '@tanstack/react-router';
import { useAuth } from '../lib/auth';
import { UIProvider } from '../lib/ui';
import { AppShell } from '../components/AppShell';
import { useCreateProject, useCreateWorkspace, useProjects, useWorkspaces } from '../lib/queries';
import { Button, Field, Logo, Spinner } from '../components/ui';

function Splash() {
  return (
    <div className="flex h-screen items-center justify-center bg-iron-950 text-ash-500">
      <Spinner size={20} />
    </div>
  );
}

/** The auth gate + UI providers + app frame wrapped around every signed-in
 *  page. Used by the authed routes instead of a pathless layout route so URLs
 *  stay clean (`/w/:wid/p/:pid`, not `/authed/...`). */
export function AuthedPage({ children }: { children: ReactNode }) {
  const { status } = useAuth();
  if (status === 'loading') return <Splash />;
  if (status === 'anon') return <Navigate to="/login" />;
  return (
    <UIProvider>
      <AppShell>{children}</AppShell>
    </UIProvider>
  );
}

export function AppRoot() {
  const { data: workspaces, isLoading: wsLoading } = useWorkspaces();
  const ws = workspaces?.[0];
  const { data: projects, isLoading: pLoading } = useProjects(ws?.id);

  if (wsLoading) return <Splash />;
  if (!ws) return <Onboarding step="workspace" />;
  if (pLoading) return <Splash />;
  const project = projects?.[0];
  if (!project) return <Onboarding step="project" wid={ws.id} />;
  return <Navigate to="/w/$wid/p/$pid" params={{ wid: ws.id, pid: project.id }} />;
}

function Onboarding({ step, wid }: { step: 'workspace' | 'project'; wid?: string }) {
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const createWorkspace = useCreateWorkspace();
  const createProject = useCreateProject(wid ?? '');

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    setBusy(true);
    try {
      if (step === 'workspace') await createWorkspace.mutateAsync(name.trim());
      else await createProject.mutateAsync({ name: name.trim() });
      setName('');
    } finally {
      setBusy(false);
    }
  }

  const copy =
    step === 'workspace'
      ? {
          eyebrow: 'Step 1 of 2',
          title: 'Name your workspace',
          help: 'A workspace holds your projects, issues, and teammates.',
          label: 'Workspace name',
          placeholder: 'Acme, Side Projects, …',
          cta: 'Create workspace',
        }
      : {
          eyebrow: 'Step 2 of 2',
          title: 'Create your first project',
          help: 'Projects group related work. You can add more any time.',
          label: 'Project name',
          placeholder: 'Web App, API, …',
          cta: 'Create project',
        };

  return (
    <div className="flex h-full items-center justify-center bg-iron-950 px-6">
      <div className="w-full max-w-[380px]">
        <Logo className="text-lg" />
        <p className="eyebrow mt-8">{copy.eyebrow}</p>
        <h1 className="mt-2 text-2xl font-semibold text-ash-100">{copy.title}</h1>
        <p className="mt-1.5 text-base text-ash-400">{copy.help}</p>
        <form onSubmit={submit} className="mt-6 space-y-4">
          <Field
            label={copy.label}
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={copy.placeholder}
            autoFocus
            required
          />
          <Button type="submit" variant="primary" loading={busy} className="h-9 w-full">
            {copy.cta}
          </Button>
        </form>
      </div>
    </div>
  );
}
