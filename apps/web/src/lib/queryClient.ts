import { QueryClient } from '@tanstack/react-query';

/** Single shared client so `logout` (and tests) can reset all server state. */
export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      retry: 1,
      refetchOnWindowFocus: false,
    },
  },
});
