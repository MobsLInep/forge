/** Response shape of the forge-api `/health` endpoint. */
export interface HealthResponse {
  status: 'ok';
  service: string;
}

/** Default base URL of the forge REST API in local development. */
export const DEFAULT_API_BASE_URL = 'http://localhost:8080';
