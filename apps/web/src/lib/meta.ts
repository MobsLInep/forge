/**
 * Domain metadata: the canonical ordering and human labels for issue status
 * and priority, plus small formatting helpers. Centralised so the list, board,
 * detail panel, and command palette all speak the same language.
 */
import type { IssuePriority, IssueStatus } from '@forge/shared';

export const STATUS_ORDER: IssueStatus[] = ['backlog', 'todo', 'in_progress', 'done', 'canceled'];

export const STATUS_LABEL: Record<IssueStatus, string> = {
  backlog: 'Backlog',
  todo: 'Todo',
  in_progress: 'In Progress',
  done: 'Done',
  canceled: 'Canceled',
};

/** The columns shown on the board, in order. Canceled is hidden from the board
 *  (it lives in the list) so the wall stays about active work. */
export const BOARD_COLUMNS: IssueStatus[] = ['backlog', 'todo', 'in_progress', 'done'];

export const PRIORITY_ORDER: IssuePriority[] = ['urgent', 'high', 'medium', 'low', 'none'];

export const PRIORITY_LABEL: Record<IssuePriority, string> = {
  none: 'No priority',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  urgent: 'Urgent',
};

/** Sort weight so "urgent" floats to the top when sorting by priority. */
export const PRIORITY_RANK: Record<IssuePriority, number> = {
  urgent: 0,
  high: 1,
  medium: 2,
  low: 3,
  none: 4,
};

/** Stable, human-readable issue ref (FRG-1, FRG-2…) derived from creation order. */
export function issueRef(seq: number): string {
  return `FRG-${seq}`;
}

const RELATIVE = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ['year', 31536000],
  ['month', 2592000],
  ['week', 604800],
  ['day', 86400],
  ['hour', 3600],
  ['minute', 60],
];

export function relativeTime(iso: string): string {
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return '';
  const diff = (then - Date.now()) / 1000;
  const abs = Math.abs(diff);
  if (abs < 45) return 'just now';
  for (const [unit, secs] of UNITS) {
    if (abs >= secs) return RELATIVE.format(Math.round(diff / secs), unit);
  }
  return 'just now';
}

/** First non-empty line of a description, for one-line previews. */
export function descPreview(desc: string | null, max = 120): string {
  if (!desc) return '';
  const line = desc.split('\n').find((l) => l.trim().length > 0) ?? '';
  const stripped = line
    .replace(/^#+\s*/, '')
    .replace(/[*_`>]/g, '')
    .trim();
  return stripped.length > max ? `${stripped.slice(0, max)}…` : stripped;
}

/** Deterministic warm/cool accent for an avatar from a name or id. */
export function avatarHue(seed: string): number {
  let h = 0;
  for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) % 360;
  return h;
}

export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  const first = parts[0];
  if (!first) return '?';
  if (parts.length === 1) return first.slice(0, 2).toUpperCase();
  const last = parts[parts.length - 1] ?? first;
  return (first.charAt(0) + last.charAt(0)).toUpperCase();
}
