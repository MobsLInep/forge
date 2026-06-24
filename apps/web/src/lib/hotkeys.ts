/**
 * A tiny, dependency-free keyboard layer. `useHotkeys` binds a map of key
 * combos to handlers on a single window listener. Combos are lowercase strings
 * like `"c"`, `"mod+k"`, `"shift+/"`, `"escape"` (`mod` = ⌘ on macOS, Ctrl
 * elsewhere). Typing in an input/textarea/contenteditable suppresses bare keys
 * but not `mod+*` or `escape`, so global commands keep working while editing.
 */
import { useEffect, useRef } from 'react';

export type HotkeyMap = Record<string, (e: KeyboardEvent) => void>;

const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform);

export function comboFor(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push('mod');
  if (e.altKey) parts.push('alt');
  if (e.shiftKey) parts.push('shift');
  let key = e.key.toLowerCase();
  if (key === ' ') key = 'space';
  // Don't double-count modifier keys themselves.
  if (!['control', 'meta', 'alt', 'shift'].includes(key)) parts.push(key);
  return parts.join('+');
}

export function isEditable(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  const tag = el.tagName;
  return (
    tag === 'INPUT' ||
    tag === 'TEXTAREA' ||
    tag === 'SELECT' ||
    el.isContentEditable ||
    el.getAttribute('role') === 'textbox'
  );
}

export function useHotkeys(map: HotkeyMap, enabled = true): void {
  const ref = useRef(map);
  ref.current = map;

  useEffect(() => {
    if (!enabled) return;
    const onKey = (e: KeyboardEvent) => {
      const combo = comboFor(e);
      const handler = ref.current[combo];
      if (!handler) return;
      const bare = !combo.includes('mod') && combo !== 'escape';
      if (bare && isEditable(e.target)) return;
      e.preventDefault();
      handler(e);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [enabled]);
}

export const MOD_LABEL = isMac ? '⌘' : 'Ctrl';
