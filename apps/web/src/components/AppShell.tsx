/**
 * The authed application frame: sidebar + routed content, with the command
 * palette, shortcut help, and the global key layer mounted once at the top so
 * they're available on every screen. The palette is assembled here (rather than
 * per-view) so ⌘K works anywhere, acting on the active project and the issue
 * currently under the keyboard cursor.
 */
import type { ReactNode } from 'react';
import { useParams } from '@tanstack/react-router';
import type { IssuePriority, IssueStatus } from '@forge/shared';
import { Sidebar } from './Sidebar';
import { CommandPalette } from './CommandPalette';
import { HelpOverlay } from './HelpOverlay';
import { BrainDumpPanel } from './ai/BrainDumpPanel';
import { RiskPanel } from './ai/RiskPanel';
import { useUI } from '../lib/ui';
import { useHotkeys } from '../lib/hotkeys';
import {
  useCreateIssue,
  useIssues,
  useMembers,
  useProjects,
  useUpdateIssue,
  useWorkspaces,
} from '../lib/queries';

export function AppShell({ children }: { children: ReactNode }) {
  const params = useParams({ strict: false }) as { wid?: string; pid?: string };
  const { data: workspaces } = useWorkspaces();
  const active = workspaces?.find((w) => w.id === params.wid) ?? workspaces?.[0];
  const wid = active?.id ?? '';
  const pid = params.pid ?? '';

  const { data: projects } = useProjects(wid || undefined);
  const { data: members } = useMembers(wid || undefined);
  const { data: issues } = useIssues(wid || undefined, pid || undefined);

  const updateIssue = useUpdateIssue(wid, pid);
  const createIssue = useCreateIssue(wid, pid);

  const {
    paletteOpen,
    setPaletteOpen,
    helpOpen,
    setHelpOpen,
    activeIssueId,
    selectedIssueId,
    openIssue,
    aiPanel,
    setAiPanel,
  } = useUI();

  const focusIssue = issues?.find((i) => i.id === (activeIssueId ?? selectedIssueId)) ?? undefined;

  // Global keys. Bare keys are suppressed while typing (see useHotkeys).
  useHotkeys({
    'mod+k': () => setPaletteOpen(!paletteOpen),
    '?': () => setHelpOpen(!helpOpen),
    'shift+/': () => setHelpOpen(!helpOpen),
    c: () => {
      if (pid) setPaletteOpen(true);
    },
  });

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-iron-950">
      <Sidebar wid={params.wid} pid={params.pid} />
      <main className="relative flex min-w-0 flex-1 flex-col">{children}</main>

      <CommandPalette
        wid={wid || undefined}
        pid={pid || undefined}
        projects={projects ?? []}
        members={members ?? []}
        focusIssue={focusIssue}
        onCreateIssue={(title) => createIssue.mutate({ title })}
        onSetStatus={(id, status: IssueStatus) => updateIssue.mutate({ id, patch: { status } })}
        onSetPriority={(id, priority: IssuePriority) =>
          updateIssue.mutate({ id, patch: { priority } })
        }
        onSetAssignee={(id, assignee) =>
          updateIssue.mutate({ id, patch: { assignee_id: assignee } })
        }
        onOpenIssue={openIssue}
        onBrainDump={pid ? () => setAiPanel('brain-dump') : undefined}
        onRiskReview={pid ? () => setAiPanel('risk') : undefined}
      />
      <HelpOverlay />

      {pid && aiPanel === 'brain-dump' && (
        <BrainDumpPanel wid={wid} pid={pid} onClose={() => setAiPanel(null)} />
      )}
      {pid && aiPanel === 'risk' && (
        <RiskPanel
          wid={wid}
          pid={pid}
          onClose={() => setAiPanel(null)}
          onOpenIssue={(id) => {
            setAiPanel(null);
            openIssue(id);
          }}
        />
      )}
    </div>
  );
}
