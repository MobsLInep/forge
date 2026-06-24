import { DEFAULT_API_BASE_URL, type HealthResponse } from './types.js';

/** Minimal typed client for the forge REST API. Grows with the API. */
export class ForgeClient {
  constructor(private readonly baseUrl: string = DEFAULT_API_BASE_URL) {}

  /** Build a fully-qualified URL for an API path. */
  url(path: string): string {
    const trimmed = path.startsWith('/') ? path : `/${path}`;
    return `${this.baseUrl}${trimmed}`;
  }

  /** Call the API health endpoint. */
  async health(): Promise<HealthResponse> {
    const res = await fetch(this.url('/health'));
    if (!res.ok) {
      throw new Error(`health check failed: ${res.status}`);
    }
    return (await res.json()) as HealthResponse;
  }
}
