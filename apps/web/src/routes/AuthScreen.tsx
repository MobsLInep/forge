/**
 * Sign in / sign up. A split screen: a dark "forge" panel that states the
 * thesis — keyboard-first work, with the heat-gauge priority system as the
 * characteristic artifact — and a compact credentials form. One component
 * serves both modes so the toggle is instant and shares all the chrome.
 */
import { useEffect, useRef, useState } from 'react';
import { Link, useNavigate } from '@tanstack/react-router';
import { useAuth } from '../lib/auth';
import { USE_MOCK } from '../lib/api';
import { Button, Field, Kbd, Logo } from '../components/ui';
import { PriorityIcon, StatusIcon } from '../components/icons';
import { MOD_LABEL } from '../lib/hotkeys';

export function AuthScreen({ mode }: { mode: 'login' | 'signup' }) {
  const { login, register, signInWithGitHub, status } = useAuth();
  const navigate = useNavigate();
  const [name, setName] = useState('');
  const [email, setEmail] = useState(USE_MOCK ? 'demo@forge.dev' : '');
  const [password, setPassword] = useState(USE_MOCK ? 'forge-demo' : '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const firstField = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (status === 'authed') navigate({ to: '/' });
  }, [status, navigate]);

  useEffect(() => {
    firstField.current?.focus();
  }, [mode]);

  async function onSubmit(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      if (mode === 'signup') await register(name.trim(), email.trim(), password);
      else await login(email.trim(), password);
      navigate({ to: '/' });
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Something went wrong. Try again.');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="grid min-h-screen lg:grid-cols-[1.05fr_1fr]">
      <ForgePanel />

      <div className="flex items-center justify-center bg-iron-950 px-6 py-12">
        <div className="w-full max-w-[360px]">
          <div className="mb-8 lg:hidden">
            <Logo className="text-xl" />
          </div>

          <h1 className="text-2xl font-semibold text-ash-100">
            {mode === 'signup' ? 'Create your forge' : 'Welcome back'}
          </h1>
          <p className="mt-1.5 text-base text-ash-400">
            {mode === 'signup'
              ? 'Set up an account to start tracking work.'
              : 'Sign in to pick up where you left off.'}
          </p>

          <form onSubmit={onSubmit} className="mt-7 space-y-4" noValidate>
            {mode === 'signup' && (
              <Field
                ref={firstField}
                label="Name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Ada Vance"
                autoComplete="name"
                required
              />
            )}
            <Field
              ref={mode === 'login' ? firstField : undefined}
              label="Email"
              type="email"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              placeholder="you@studio.dev"
              autoComplete="email"
              required
            />
            <Field
              label="Password"
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder="••••••••"
              autoComplete={mode === 'signup' ? 'new-password' : 'current-password'}
              minLength={8}
              required
            />

            {error && (
              <p
                role="alert"
                className="rounded-md border border-heat-urgent/30 bg-heat-urgent/10 px-3 py-2 text-sm text-heat-urgent"
              >
                {error}
              </p>
            )}

            <Button type="submit" variant="primary" loading={busy} className="h-9 w-full">
              {mode === 'signup' ? 'Create account' : 'Sign in'}
            </Button>
          </form>

          <div className="my-5 flex items-center gap-3 text-2xs uppercase tracking-widest text-ash-600">
            <span className="h-px flex-1 bg-iron-750" />
            or
            <span className="h-px flex-1 bg-iron-750" />
          </div>

          <Button type="button" onClick={signInWithGitHub} className="h-9 w-full">
            <GitHubMark />
            Continue with GitHub
          </Button>

          <p className="mt-7 text-center text-sm text-ash-400">
            {mode === 'signup' ? (
              <>
                Already have an account?{' '}
                <Link to="/login" className="text-ember hover:underline">
                  Sign in
                </Link>
              </>
            ) : (
              <>
                New to forge?{' '}
                <Link to="/signup" className="text-ember hover:underline">
                  Create one
                </Link>
              </>
            )}
          </p>
        </div>
      </div>
    </div>
  );
}

/** The brand thesis panel. The hero is a stack of real-looking issue rows so a
 *  first-time visitor sees exactly what the product is — status glyphs, the heat
 *  priority gauge, and keyboard hints — before reading a word of marketing. */
function ForgePanel() {
  const rows: {
    title: string;
    status: Parameters<typeof StatusIcon>[0]['status'];
    priority: Parameters<typeof PriorityIcon>[0]['priority'];
    ref: string;
  }[] = [
    {
      title: 'Reduce cold-start to under 100ms',
      status: 'in_progress',
      priority: 'urgent',
      ref: 'FRG-12',
    },
    { title: 'Command palette fuzzy ranking', status: 'todo', priority: 'high', ref: 'FRG-08' },
    {
      title: 'Board drag reorders by fractional key',
      status: 'in_progress',
      priority: 'medium',
      ref: 'FRG-05',
    },
    { title: 'Color-blind safe priority cues', status: 'backlog', priority: 'low', ref: 'FRG-21' },
  ];
  return (
    <div className="relative hidden flex-col justify-between overflow-hidden border-r border-iron-800 bg-iron-900 p-10 lg:flex">
      {/* Ambient forge glow — the only place heat bleeds into the background. */}
      <div
        className="pointer-events-none absolute -right-32 top-1/3 h-[420px] w-[420px] rounded-full opacity-60 blur-3xl"
        style={{ background: 'radial-gradient(circle, rgba(240,100,30,0.22), transparent 70%)' }}
        aria-hidden
      />
      <div className="relative">
        <Logo className="text-xl" />
      </div>

      <div className="relative max-w-md">
        <p className="eyebrow mb-4">Keyboard-first work management</p>
        <h2 className="text-3xl font-semibold leading-[1.05] text-ash-100">
          Move work at the
          <br />
          speed of thought.
        </h2>
        <p className="mt-4 max-w-sm text-md leading-relaxed text-ash-400">
          Triage, reorder and ship without lifting your hands from the keys. Priority glows like
          tempered steel — the hotter the bar, the more urgent the work.
        </p>

        <div className="mt-8 space-y-px overflow-hidden rounded-lg border border-iron-750 bg-iron-850/80">
          {rows.map((r) => (
            <div key={r.ref} className="flex items-center gap-3 px-3.5 py-2.5">
              <PriorityIcon priority={r.priority} />
              <StatusIcon status={r.status} />
              <span className="font-mono text-2xs text-ash-500">{r.ref}</span>
              <span className="flex-1 truncate text-sm text-ash-200">{r.title}</span>
            </div>
          ))}
        </div>
      </div>

      <div className="relative flex items-center gap-2 text-sm text-ash-500">
        <span>Press</span>
        <Kbd>{MOD_LABEL}</Kbd>
        <Kbd>K</Kbd>
        <span>anywhere to command forge.</span>
      </div>
    </div>
  );
}

function GitHubMark() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="currentColor" aria-hidden>
      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
    </svg>
  );
}
