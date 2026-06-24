/**
 * OptionMenu — an anchored, keyboard-navigable picker used by every inline
 * editor (status, priority, assignee, labels) and as a building block. Arrow
 * keys move the highlight, Enter selects, Escape closes, and typing filters.
 * The parent renders it inside a `relative` wrapper; it positions itself just
 * below (or above) the anchor.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useDismiss } from './ui';

export interface Option {
  id: string;
  label: string;
  icon?: ReactNode;
  hint?: ReactNode;
  keywords?: string;
}

export function OptionMenu({
  options,
  selectedIds,
  onSelect,
  onClose,
  searchable = true,
  placeholder = 'Search…',
  align = 'left',
  width = 224,
  footer,
}: {
  options: Option[];
  selectedIds?: string[];
  onSelect: (id: string) => void;
  onClose: () => void;
  searchable?: boolean;
  placeholder?: string;
  align?: 'left' | 'right';
  width?: number;
  footer?: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  useDismiss(ref, onClose);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter((o) => (o.label + ' ' + (o.keywords ?? '')).toLowerCase().includes(q));
  }, [options, query]);

  useEffect(() => setActive(0), [query]);
  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setActive((a) => Math.min(a + 1, filtered.length - 1));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setActive((a) => Math.max(a - 1, 0));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const opt = filtered[active];
      if (opt) onSelect(opt.id);
    }
  };

  return (
    <div
      ref={ref}
      role="listbox"
      onKeyDown={onKeyDown}
      className={`absolute top-[calc(100%+4px)] z-40 overflow-hidden rounded-lg border border-iron-700 bg-iron-850 shadow-panel animate-scale-in ${align === 'right' ? 'right-0' : 'left-0'}`}
      style={{ width }}
    >
      {searchable && (
        <div className="border-b border-iron-750 p-1.5">
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={placeholder}
            className="h-7 w-full rounded bg-transparent px-1.5 text-base text-ash-100 placeholder:text-ash-500 focus:outline-none"
          />
        </div>
      )}
      <ul className="max-h-64 overflow-y-auto p-1">
        {filtered.length === 0 && <li className="px-2 py-2 text-sm text-ash-500">No matches</li>}
        {filtered.map((o, i) => {
          const selected = selectedIds?.includes(o.id);
          return (
            <li key={o.id}>
              <button
                type="button"
                role="option"
                aria-selected={selected}
                onMouseEnter={() => setActive(i)}
                onClick={() => onSelect(o.id)}
                className={`flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-left text-sm ${
                  i === active ? 'bg-iron-700 text-ash-100' : 'text-ash-200'
                }`}
              >
                {o.icon && <span className="flex w-4 shrink-0 justify-center">{o.icon}</span>}
                <span className="flex-1 truncate">{o.label}</span>
                {o.hint}
                {selected && <span className="text-ember">✓</span>}
              </button>
            </li>
          );
        })}
      </ul>
      {footer}
    </div>
  );
}
