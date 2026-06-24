/**
 * The shortcut cheatsheet (press ?). Makes the keyboard layer discoverable —
 * every binding the app honours, grouped by where it applies. This is the
 * single source of truth shown to users; the bindings themselves live next to
 * the views that own them.
 */
import { useRef } from 'react';
import { useUI } from '../lib/ui';
import { MOD_LABEL } from '../lib/hotkeys';
import { useDismiss } from './ui';

const GROUPS: { name: string; keys: [string[], string][] }[] = [
  {
    name: 'Global',
    keys: [
      [[MOD_LABEL, 'K'], 'Open command palette'],
      [['?'], 'Toggle this cheatsheet'],
      [['C'], 'Create issue'],
      [['/'], 'Focus search'],
    ],
  },
  {
    name: 'Navigation',
    keys: [
      [['J'], 'Move selection down'],
      [['K'], 'Move selection up'],
      [['↵'], 'Open selected issue'],
      [['Esc'], 'Close panel / overlay'],
    ],
  },
  {
    name: 'On the selected issue',
    keys: [
      [['S'], 'Change status'],
      [['P'], 'Change priority'],
      [['A'], 'Assign'],
      [['X'], 'Delete issue'],
    ],
  },
  {
    name: 'Views',
    keys: [
      [['B'], 'Switch to board'],
      [['L'], 'Switch to list'],
    ],
  },
];

export function HelpOverlay() {
  const { helpOpen, setHelpOpen } = useUI();
  const ref = useRef<HTMLDivElement>(null);
  useDismiss(ref, () => setHelpOpen(false), helpOpen);
  if (!helpOpen) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center px-4">
      <div
        className="absolute inset-0 bg-iron-950/70 backdrop-blur-sm animate-fade-in"
        aria-hidden
      />
      <div
        ref={ref}
        role="dialog"
        aria-label="Keyboard shortcuts"
        className="relative w-full max-w-[620px] overflow-hidden rounded-xl border border-iron-700 bg-iron-850 shadow-panel animate-scale-in"
      >
        <div className="flex items-center justify-between border-b border-iron-750 px-5 py-3.5">
          <h2 className="text-md font-semibold text-ash-100">Keyboard shortcuts</h2>
          <button
            type="button"
            onClick={() => setHelpOpen(false)}
            className="rounded px-2 py-1 text-sm text-ash-400 hover:text-ash-100"
          >
            Esc
          </button>
        </div>
        <div className="grid grid-cols-1 gap-x-10 gap-y-5 p-5 sm:grid-cols-2">
          {GROUPS.map((g) => (
            <div key={g.name}>
              <div className="eyebrow mb-2">{g.name}</div>
              <ul className="space-y-1.5">
                {g.keys.map(([keys, label]) => (
                  <li key={label} className="flex items-center justify-between gap-4">
                    <span className="text-sm text-ash-300">{label}</span>
                    <span className="flex shrink-0 items-center gap-1">
                      {keys.map((k) => (
                        <kbd key={k} className="kbd">
                          {k}
                        </kbd>
                      ))}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
