/**
 * GitHub OAuth landing. Forward-compatible with a backend that redirects here
 * with `?token=` after the exchange. (The Phase 1 API currently returns the
 * session as JSON from `/auth/github/callback`; wiring it to redirect here is a
 * one-line backend change.) On a token we persist the session and continue; on
 * an error we explain and offer a way back.
 */
import { useEffect, useState } from 'react';
import { Link, useNavigate, useSearch } from '@tanstack/react-router';
import { saveToken } from '../lib/api';
import { useAuth } from '../lib/auth';
import { Logo, Spinner } from '../components/ui';

export function GitHubCallback() {
  const search = useSearch({ strict: false }) as { token?: string; error?: string };
  const navigate = useNavigate();
  const { logout } = useAuth();
  const [error, setError] = useState<string | null>(search.error ?? null);

  useEffect(() => {
    if (search.token) {
      saveToken(search.token);
      // Force a fresh /auth/me on the next screen.
      logout();
      saveToken(search.token);
      navigate({ to: '/' });
    } else if (!search.error) {
      setError('No sign-in token was returned by GitHub.');
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className="flex min-h-screen flex-col items-center justify-center gap-4 bg-iron-950 text-ash-300">
      <Logo className="text-xl" />
      {error ? (
        <div className="max-w-sm text-center">
          <p className="text-base text-heat-urgent">{error}</p>
          <Link to="/login" className="mt-3 inline-block text-sm text-ember hover:underline">
            Back to sign in
          </Link>
        </div>
      ) : (
        <p className="flex items-center gap-2 text-sm">
          <Spinner /> Finishing GitHub sign-in…
        </p>
      )}
    </div>
  );
}
