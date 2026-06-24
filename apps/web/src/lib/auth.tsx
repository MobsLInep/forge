/**
 * Authentication context. Holds the signed-in user, persists the session token,
 * and exposes sign-in / sign-up / sign-out. On load it re-validates a persisted
 * token via `GET /auth/me`; a failure quietly drops to the signed-out state.
 */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import { DEFAULT_API_BASE_URL, type User } from '@forge/shared';
import { api, loadToken, saveToken, USE_MOCK } from './api';
import { queryClient } from './queryClient';

type Status = 'loading' | 'authed' | 'anon';

interface AuthValue {
  user: User | null;
  status: Status;
  login: (email: string, password: string) => Promise<void>;
  register: (name: string, email: string, password: string) => Promise<void>;
  signInWithGitHub: () => void;
  logout: () => void;
}

const AuthContext = createContext<AuthValue | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<User | null>(null);
  const [status, setStatus] = useState<Status>('loading');

  useEffect(() => {
    const token = loadToken();
    if (!token) {
      setStatus('anon');
      return;
    }
    let alive = true;
    api
      .me()
      .then((u) => {
        if (!alive) return;
        setUser(u);
        setStatus('authed');
      })
      .catch(() => {
        if (!alive) return;
        saveToken(null);
        setStatus('anon');
      });
    return () => {
      alive = false;
    };
  }, []);

  const login = useCallback(async (email: string, password: string) => {
    const res = await api.login({ email, password });
    saveToken(res.token);
    setUser(res.user);
    setStatus('authed');
  }, []);

  const register = useCallback(async (name: string, email: string, password: string) => {
    const res = await api.register({ name, email, password });
    saveToken(res.token);
    setUser(res.user);
    setStatus('authed');
  }, []);

  const signInWithGitHub = useCallback(() => {
    if (USE_MOCK) {
      // Offline demo: there is no OAuth round-trip, so just establish a session.
      void login('demo@forge.dev', 'github');
      return;
    }
    const base = (import.meta.env.VITE_API_BASE_URL as string) || DEFAULT_API_BASE_URL;
    window.location.href = `${base}/auth/github`;
  }, [login]);

  const logout = useCallback(() => {
    saveToken(null);
    setUser(null);
    setStatus('anon');
    queryClient.clear();
  }, []);

  const value = useMemo(
    () => ({ user, status, login, register, signInWithGitHub, logout }),
    [user, status, login, register, signInWithGitHub, logout],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthValue {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error('useAuth must be used within <AuthProvider>');
  return ctx;
}
