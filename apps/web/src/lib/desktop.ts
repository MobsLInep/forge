/**
 * Desktop (Tauri) bridge.
 *
 * The web build and the Tauri desktop build ship the *same* frontend (see the
 * project invariant). Everything here feature-detects Tauri at runtime via the
 * global API (`app.withGlobalTauri` in `tauri.conf.json`) and degrades to a
 * no-op in the browser, so nothing here changes the web behaviour.
 *
 * It provides the JS half of the native niceties wired in
 * `apps/desktop/src-tauri/src/lib.rs`:
 *   - native notifications for assignments and mentions,
 *   - deep links (`forge://issue/<wid>/<pid>/<iid>`) that navigate the app,
 *   - an "update available" toast driven by the Rust updater check.
 */
import type { AnyRouter } from '@tanstack/react-router';

// --- Minimal shape of the global Tauri API (withGlobalTauri) ---------------
type UnlistenFn = () => void;
interface TauriEventApi {
  listen<T>(event: string, handler: (e: { payload: T }) => void): Promise<UnlistenFn>;
}
interface TauriNotificationApi {
  isPermissionGranted(): Promise<boolean>;
  requestPermission(): Promise<'granted' | 'denied' | 'default'>;
  sendNotification(opts: { title: string; body?: string } | string): void;
}
interface TauriGlobal {
  event: TauriEventApi;
  notification: TauriNotificationApi;
}

function tauri(): TauriGlobal | undefined {
  if (typeof window === 'undefined') return undefined;
  return (window as unknown as { __TAURI__?: TauriGlobal }).__TAURI__;
}

/** True when running inside the Tauri desktop shell (not the browser). */
export function isDesktop(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

// --- Native notifications --------------------------------------------------

let permissionChecked = false;
let permissionGranted = false;

/**
 * Raise a native OS notification. No-op in the browser. Requests permission
 * once, lazily. `onClick` runs if the platform delivers a click (best-effort).
 */
export async function notifyDesktop(title: string, body?: string): Promise<void> {
  const t = tauri();
  if (!isDesktop() || !t) return;
  try {
    if (!permissionChecked) {
      permissionGranted = await t.notification.isPermissionGranted();
      if (!permissionGranted) {
        permissionGranted = (await t.notification.requestPermission()) === 'granted';
      }
      permissionChecked = true;
    }
    if (permissionGranted) t.notification.sendNotification({ title, body });
  } catch {
    // Notifications are a nicety; never let them throw into app code.
  }
}

// --- Mentions --------------------------------------------------------------

/**
 * Extract the member display-names @mentioned in a body of text. Matches
 * `@Name` / `@Name Surname` against the known member names (longest first so
 * "@Ada Lovelace" wins over "@Ada"). Pure + case-insensitive.
 */
export function extractMentions(text: string, memberNames: string[]): string[] {
  const lower = text.toLowerCase();
  const hits = new Set<string>();
  for (const name of [...memberNames].sort((a, b) => b.length - a.length)) {
    if (!name) continue;
    if (lower.includes(`@${name.toLowerCase()}`)) hits.add(name);
  }
  return [...hits];
}

// --- Deep links ------------------------------------------------------------

export interface IssueTarget {
  wid: string;
  pid: string;
  iid: string;
}

/** Parse `forge://issue/<wid>/<pid>/<iid>` → target, or null if it isn't one. */
export function parseIssueDeepLink(url: string): IssueTarget | null {
  try {
    const u = new URL(url);
    if (u.protocol !== 'forge:' || u.host !== 'issue') return null;
    const [wid, pid, iid] = u.pathname.replace(/^\//, '').split('/');
    if (!wid || !pid || !iid) return null;
    return { wid, pid, iid };
  } catch {
    return null;
  }
}

/** DOM event ProjectView listens on to open a deep-linked issue once mounted. */
export const OPEN_ISSUE_EVENT = 'forge:open-issue';

/**
 * Wire the Rust-side events to the app. Call once at startup. No-op in the
 * browser. Returns a cleanup function.
 *
 * On a `forge://deep-link`, navigate to the project route and dispatch
 * {@link OPEN_ISSUE_EVENT} so the (now-mounted) ProjectView opens the issue.
 * On `forge://update-available`, raise a native notification.
 */
export function initDesktopBridge(router: AnyRouter): UnlistenFn {
  const t = tauri();
  if (!isDesktop() || !t) return () => {};

  const unlisteners: UnlistenFn[] = [];

  void t.event
    .listen<string[] | string>('forge://deep-link', ({ payload }) => {
      const urls = Array.isArray(payload) ? payload : [payload];
      for (const url of urls) {
        const target = parseIssueDeepLink(url);
        if (!target) continue;
        void router.navigate({
          to: '/w/$wid/p/$pid',
          params: { wid: target.wid, pid: target.pid },
        });
        // Let the route mount before asking it to open the issue panel.
        window.setTimeout(() => {
          window.dispatchEvent(new CustomEvent<IssueTarget>(OPEN_ISSUE_EVENT, { detail: target }));
        }, 50);
      }
    })
    .then((u) => unlisteners.push(u));

  void t.event
    .listen<string>('forge://update-available', ({ payload }) => {
      void notifyDesktop('Update available', `forge ${payload} is ready to install.`);
    })
    .then((u) => unlisteners.push(u));

  return () => unlisteners.forEach((u) => u());
}
