import { createRootRoute, createRoute, createRouter, Outlet } from '@tanstack/react-router';
import { AuthScreen } from './routes/AuthScreen';
import { GitHubCallback } from './routes/GitHubCallback';
import { AppRoot, AuthedPage } from './routes/AppRoot';
import { ProjectView } from './routes/ProjectView';

const rootRoute = createRootRoute({ component: () => <Outlet /> });

const loginRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/login',
  component: () => <AuthScreen mode="login" />,
});

const signupRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/signup',
  component: () => <AuthScreen mode="signup" />,
});

const callbackRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/auth/callback',
  validateSearch: (s: Record<string, unknown>): { token?: string; error?: string } => ({
    token: typeof s.token === 'string' ? s.token : undefined,
    error: typeof s.error === 'string' ? s.error : undefined,
  }),
  component: GitHubCallback,
});

// Authed pages each wrap their content in AuthedPage (gate + providers + shell).
const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/',
  component: () => (
    <AuthedPage>
      <AppRoot />
    </AuthedPage>
  ),
});

const projectRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/w/$wid/p/$pid',
  component: () => (
    <AuthedPage>
      <ProjectView />
    </AuthedPage>
  ),
});

const routeTree = rootRoute.addChildren([
  loginRoute,
  signupRoute,
  callbackRoute,
  indexRoute,
  projectRoute,
]);

export const router = createRouter({ routeTree, defaultPreload: 'intent' });

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}
