/**
 * Global UI state shared across the shell: which overlay is open (command
 * palette, shortcut help) and which issue the detail panel is showing. Kept out
 * of the URL deliberately — these are ephemeral view states, not navigations,
 * so they compose cleanly over both the list and board without route churn.
 */
import { createContext, useContext, useMemo, useState, type ReactNode } from 'react';

export type ViewMode = 'list' | 'board';

/** Which AI overlay (if any) is open. Both are project-scoped. */
export type AiPanel = 'brain-dump' | 'risk' | null;

interface UIValue {
  paletteOpen: boolean;
  setPaletteOpen: (v: boolean) => void;
  helpOpen: boolean;
  setHelpOpen: (v: boolean) => void;
  activeIssueId: string | null;
  openIssue: (id: string) => void;
  closeIssue: () => void;
  /** The row the keyboard cursor is on (list/board). Lets the shell-level
   *  command palette act on "the issue under focus" without prop-drilling. */
  selectedIssueId: string | null;
  setSelectedIssueId: (id: string | null) => void;
  /** The open AI overlay (brain-dump / risk), assembled in the app shell so
   *  the command palette can open it from anywhere. */
  aiPanel: AiPanel;
  setAiPanel: (p: AiPanel) => void;
}

const UIContext = createContext<UIValue | null>(null);

export function UIProvider({ children }: { children: ReactNode }) {
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [helpOpen, setHelpOpen] = useState(false);
  const [activeIssueId, setActiveIssueId] = useState<string | null>(null);
  const [selectedIssueId, setSelectedIssueId] = useState<string | null>(null);
  const [aiPanel, setAiPanel] = useState<AiPanel>(null);

  const value = useMemo<UIValue>(
    () => ({
      paletteOpen,
      setPaletteOpen,
      helpOpen,
      setHelpOpen,
      activeIssueId,
      openIssue: setActiveIssueId,
      closeIssue: () => setActiveIssueId(null),
      selectedIssueId,
      setSelectedIssueId,
      aiPanel,
      setAiPanel,
    }),
    [paletteOpen, helpOpen, activeIssueId, selectedIssueId, aiPanel],
  );

  return <UIContext.Provider value={value}>{children}</UIContext.Provider>;
}

export function useUI(): UIValue {
  const ctx = useContext(UIContext);
  if (!ctx) throw new Error('useUI must be used within <UIProvider>');
  return ctx;
}
