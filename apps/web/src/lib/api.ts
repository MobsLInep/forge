/**
 * API access layer.
 *
 * The app programs against the {@link Api} interface, not a concrete class, so
 * it can run two ways without changing a line of feature code:
 *
 *  - against the real Phase 1 REST API via `@forge/shared`'s `ForgeClient`
 *    (the default), or
 *  - against an in-memory {@link MockForgeClient} (when `VITE_FORGE_MOCK=1`),
 *    which seeds demo data and persists to localStorage. The mock is what the
 *    Playwright e2e flows and offline screenshots run against — no Postgres,
 *    deterministic, identical UI.
 */
import {
  ForgeClient,
  type AddMemberRequest,
  type AuthResponse,
  type BrainDumpRequest,
  type BrainDumpResponse,
  type Comment,
  type CommentRequest,
  type CreateIssueRequest,
  type CreateLabelRequest,
  type CreateProjectRequest,
  type CreateWorkspaceRequest,
  type Issue,
  type IssueListFilter,
  type Label,
  type LoginRequest,
  type MoveIssueRequest,
  type Project,
  type RegisterRequest,
  type RiskResponse,
  type SetIssueLabelsRequest,
  type TriageRequest,
  type TriageResponse,
  type UpdateIssueRequest,
  type UpdateProjectRequest,
  type User,
  type Workspace,
  type WorkspaceMember,
} from '@forge/shared';
import { MockForgeClient } from './mockClient';

/** The slice of the forge API surface the web app actually consumes. */
export interface Api {
  setToken(token: string | null): void;
  register(body: RegisterRequest): Promise<AuthResponse>;
  login(body: LoginRequest): Promise<AuthResponse>;
  me(): Promise<User>;
  listWorkspaces(): Promise<Workspace[]>;
  createWorkspace(body: CreateWorkspaceRequest): Promise<Workspace>;
  listMembers(wid: string): Promise<WorkspaceMember[]>;
  addMember(wid: string, body: AddMemberRequest): Promise<WorkspaceMember>;
  listProjects(wid: string): Promise<Project[]>;
  createProject(wid: string, body: CreateProjectRequest): Promise<Project>;
  updateProject(wid: string, pid: string, body: UpdateProjectRequest): Promise<Project>;
  listIssues(wid: string, pid: string, filter?: IssueListFilter): Promise<Issue[]>;
  createIssue(wid: string, pid: string, body: CreateIssueRequest): Promise<Issue>;
  getIssue(wid: string, pid: string, iid: string): Promise<Issue>;
  updateIssue(wid: string, pid: string, iid: string, body: UpdateIssueRequest): Promise<Issue>;
  moveIssue(wid: string, pid: string, iid: string, body: MoveIssueRequest): Promise<Issue>;
  setIssueLabels(
    wid: string,
    pid: string,
    iid: string,
    body: SetIssueLabelsRequest,
  ): Promise<Issue>;
  deleteIssue(wid: string, pid: string, iid: string): Promise<void>;
  listLabels(wid: string): Promise<Label[]>;
  createLabel(wid: string, body: CreateLabelRequest): Promise<Label>;
  listComments(wid: string, pid: string, iid: string): Promise<Comment[]>;
  createComment(wid: string, pid: string, iid: string, body: CommentRequest): Promise<Comment>;
  deleteComment(wid: string, pid: string, iid: string, cid: string): Promise<void>;
  brainDump(wid: string, pid: string, body: BrainDumpRequest): Promise<BrainDumpResponse>;
  triage(wid: string, pid: string, body: TriageRequest): Promise<TriageResponse>;
  risk(wid: string, pid: string): Promise<RiskResponse>;
}

const TOKEN_KEY = 'forge.token';

export const USE_MOCK =
  import.meta.env.VITE_FORGE_MOCK === '1' || import.meta.env.VITE_FORGE_MOCK === 'true';

function createClient(): Api {
  if (USE_MOCK) return new MockForgeClient();
  const base = import.meta.env.VITE_API_BASE_URL as string | undefined;
  return new ForgeClient(base) satisfies Api;
}

export const api: Api = createClient();

export function loadToken(): string | null {
  try {
    return localStorage.getItem(TOKEN_KEY);
  } catch {
    return null;
  }
}

export function saveToken(token: string | null): void {
  try {
    if (token) localStorage.setItem(TOKEN_KEY, token);
    else localStorage.removeItem(TOKEN_KEY);
  } catch {
    /* storage unavailable (private mode / SSR) — token stays in memory only */
  }
  api.setToken(token);
}

// Re-hydrate any persisted session token on module load.
api.setToken(loadToken());
