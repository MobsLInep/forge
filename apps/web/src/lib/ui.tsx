/**
 * Global UI state shared across the shell: which overlay is open (command
 * palette, shortcut help) and which issue the detail panel is showing. Kept out
 * of the URL deliberately — these are ephemeral view states, not navigations,
 * so they compose cleanly over both the list and board without route churn.
 */
import { createContext, useContext, useMemo, useState, type ReactNode } from 'react';

export type ViewMode = 'list' | 'board';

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
}

const UIContext = createContext<UIValue | null>(null);

export function UIProvider({ children }: { children: ReactNode }) {
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [helpOpen, setHelpOpen] = useState(false);
  const [activeIssueId, setActiveIssueId] = useState<string | null>(null);
  const [selectedIssueId, setSelectedIssueId] = useState<string | null>(null);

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
    }),
    [paletteOpen, helpOpen, activeIssueId, selectedIssueId],
  );

  return <UIContext.Provider value={value}>{children}</UIContext.Provider>;
}

export function useUI(): UIValue {
  const ctx = useContext(UIContext);
  if (!ctx) throw new Error('useUI must be used within <UIProvider>');
  return ctx;
}
