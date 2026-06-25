/**
 * Presence + connection-status UI for the realtime layer.
 *
 * `ConnectionDot` is a subtle indicator of the sync socket's state;
 * `PresenceAvatars` shows the other people currently viewing the project (from
 * Yjs awareness). Both are no-ops/quiet in offline mock mode (`status` `local`).
 */
import type { ConnStatus, Peer } from '../lib/collab';

const STATUS_META: Record<ConnStatus, { color: string; label: string; pulse: boolean }> = {
  local: { color: '#64748b', label: 'Offline', pulse: false },
  connecting: { color: '#facc15', label: 'Connecting…', pulse: true },
  connected: { color: '#34d399', label: 'Live', pulse: false },
  disconnected: { color: '#fb7185', label: 'Reconnecting…', pulse: true },
};

export function ConnectionDot({ status }: { status: ConnStatus }) {
  const meta = STATUS_META[status];
  return (
    <span
      className="flex items-center gap-1.5 text-2xs text-ash-400"
      title={`Realtime: ${meta.label}`}
    >
      <span
        className={`h-2 w-2 rounded-full ${meta.pulse ? 'animate-pulse' : ''}`}
        style={{ background: meta.color }}
        aria-hidden
      />
      <span className="hidden md:inline">{meta.label}</span>
    </span>
  );
}

export function PresenceAvatars({ peers }: { peers: Peer[] }) {
  if (peers.length === 0) return null;
  // De-duplicate by user id (a person may have multiple tabs open).
  const byUser = new Map<string, Peer>();
  for (const p of peers) byUser.set(p.user.id, p);
  const unique = [...byUser.values()].slice(0, 5);
  const extra = byUser.size - unique.length;

  return (
    <div className="flex items-center -space-x-1.5" aria-label={`${byUser.size} viewing`}>
      {unique.map((p) => (
        <Avatar key={p.user.id} name={p.user.name} color={p.user.color} />
      ))}
      {extra > 0 && (
        <span className="flex h-6 w-6 items-center justify-center rounded-full border border-iron-900 bg-iron-800 text-2xs text-ash-300">
          +{extra}
        </span>
      )}
    </div>
  );
}

export function Avatar({
  name,
  color,
  size = 24,
}: {
  name: string;
  color: string;
  size?: number;
}) {
  const initials = name
    .split(/\s+/)
    .map((p) => p[0])
    .slice(0, 2)
    .join('')
    .toUpperCase();
  return (
    <span
      className="flex items-center justify-center rounded-full border-2 border-iron-900 font-medium text-iron-950"
      style={{ background: color, width: size, height: size, fontSize: size * 0.42 }}
      title={name}
    >
      {initials}
    </span>
  );
}
