import { DEFAULT_API_BASE_URL } from '@forge/shared';

/**
 * Phase 0 landing screen. Confirms the frontend builds and runs in both the
 * browser and the Tauri desktop shell. No product features yet.
 */
export function App() {
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-4 bg-zinc-950 text-zinc-100">
      <h1 className="text-4xl font-semibold tracking-tight">forge</h1>
      <p className="text-zinc-400">AI-native, keyboard-first work management.</p>
      <span className="rounded-full border border-amber-500/40 bg-amber-500/10 px-3 py-1 text-sm text-amber-300">
        Phase 0 · under construction
      </span>
      <code className="text-xs text-zinc-500">API: {DEFAULT_API_BASE_URL}</code>
    </main>
  );
}
