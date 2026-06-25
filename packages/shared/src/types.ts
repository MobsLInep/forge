/**
 * Shared API types for forge.
 *
 * These mirror the Rust models in `services/api/src/models.rs` exactly — same
 * field names (snake_case, as serialized by serde) and the same enum string
 * values. When either side changes, change both. The Rust integration tests and
 * the consumers of this package together act as the guard that they stay
 * aligned.
 *
 * Timestamps are RFC 3339 strings (serde serializes `DateTime<Utc>` that way).
 * Nullable columns are `T | null` (serde serializes `Option::None` as `null`).
 */

/** Response shape of the forge-api `/health` endpoint. */
export interface HealthResponse {
  status: 'ok';
  service: string;
}

/** Default base URL of the forge REST API in local development. */
export const DEFAULT_API_BASE_URL = 'http://localhost:8080';

/** Default base URL of the forge realtime sync server (WebSocket). */
export const DEFAULT_SYNC_BASE_URL = 'ws://localhost:8081';

/** The Yjs room name for a project's collaborative board document. */
export function projectRoom(projectId: string): string {
  return `project:${projectId}`;
}

/**
 * Build the sync server WebSocket URL for a project document. The JWT and room
 * are passed as query params so the server can authorize the connection at the
 * WebSocket upgrade (see `services/sync/src/auth.rs`).
 */
export function projectSyncUrl(projectId: string, token: string, base = DEFAULT_SYNC_BASE_URL): string {
  const room = projectRoom(projectId);
  return `${base}/sync?doc=${encodeURIComponent(room)}&token=${encodeURIComponent(token)}`;
}

// --- Enums (string unions matching the Postgres + serde enums) -------------

/** Mirrors `workspace_role`. */
export type WorkspaceRole = 'owner' | 'member';

/** Mirrors `issue_status`. */
export type IssueStatus = 'backlog' | 'todo' | 'in_progress' | 'done' | 'canceled';

/** Mirrors `issue_priority`. */
export type IssuePriority = 'none' | 'low' | 'medium' | 'high' | 'urgent';

// --- Resources -------------------------------------------------------------

/** Public view of a user. Never includes the password hash. */
export interface User {
  id: string;
  email: string;
  name: string;
  avatar_url: string | null;
  created_at: string;
}

/** A workspace plus the requesting user's role in it. */
export interface Workspace {
  id: string;
  name: string;
  slug: string;
  role: WorkspaceRole;
  created_by: string;
  created_at: string;
  updated_at: string;
}

/** A member of a workspace (joined with their user record). */
export interface WorkspaceMember {
  user_id: string;
  email: string;
  name: string;
  avatar_url: string | null;
  role: WorkspaceRole;
  created_at: string;
}

export interface Project {
  id: string;
  workspace_id: string;
  name: string;
  description: string | null;
  created_by: string;
  created_at: string;
  updated_at: string;
}

/**
 * An issue as returned by the API: the row fields plus the ids of attached
 * labels (the Rust `IssueResponse`, where `label_ids` is flattened alongside
 * the issue fields).
 */
export interface Issue {
  id: string;
  project_id: string;
  /** Per-project sequential number; the human handle is `forge-<number>`. */
  number: number;
  title: string;
  description: string | null;
  status: IssueStatus;
  priority: IssuePriority;
  assignee_id: string | null;
  created_by: string;
  /** Opaque fractional-index key; sort ascending for board/list order. */
  order_key: string;
  created_at: string;
  updated_at: string;
  label_ids: string[];
}

export interface Label {
  id: string;
  workspace_id: string;
  name: string;
  color: string;
  created_at: string;
}

export interface Comment {
  id: string;
  issue_id: string;
  author_id: string;
  body: string;
  created_at: string;
  updated_at: string;
}

// --- Auth ------------------------------------------------------------------

export interface AuthResponse {
  token: string;
  user: User;
}

export interface RegisterRequest {
  email: string;
  name: string;
  password: string;
}

export interface LoginRequest {
  email: string;
  password: string;
}

// --- Request payloads ------------------------------------------------------

export interface CreateWorkspaceRequest {
  name: string;
  slug?: string;
}

export interface UpdateWorkspaceRequest {
  name?: string;
  slug?: string;
}

export interface AddMemberRequest {
  email: string;
  role?: WorkspaceRole;
}

export interface CreateProjectRequest {
  name: string;
  description?: string;
}

export interface UpdateProjectRequest {
  name?: string;
  description?: string;
}

export interface CreateIssueRequest {
  title: string;
  description?: string;
  status?: IssueStatus;
  priority?: IssuePriority;
  assignee_id?: string;
  label_ids?: string[];
}

export interface UpdateIssueRequest {
  title?: string;
  description?: string | null;
  status?: IssueStatus;
  priority?: IssuePriority;
  /** `string` assigns, `null` unassigns, omitted leaves it unchanged. */
  assignee_id?: string | null;
}

/** Reposition an issue between two neighbours; `null` means head/tail. */
export interface MoveIssueRequest {
  prev_id?: string | null;
  next_id?: string | null;
}

export interface SetIssueLabelsRequest {
  label_ids: string[];
}

export interface CreateLabelRequest {
  name: string;
  color?: string;
}

export interface UpdateLabelRequest {
  name?: string;
  color?: string;
}

export interface CommentRequest {
  body: string;
}

/** Optional filters for listing issues in a project. */
export interface IssueListFilter {
  status?: IssueStatus;
  assignee_id?: string;
}

/** Stable error envelope returned by every failing endpoint. */
export interface ApiErrorBody {
  error: {
    code: string;
    message: string;
  };
}

// --- AI assist (Phase 4) ---------------------------------------------------
//
// These mirror the Rust shapes in `services/api/src/ai`. All AI work happens
// server-side; any provider key stays on the server. By default the API fans
// out across free, key-less providers with automatic failover, so `provider`
// names whichever one actually answered — falling back to `"mock"` (the
// deterministic offline provider) when the network is unavailable.

/** Which provider answered an AI request. `"mock"` means the offline
 *  deterministic fixture; the rest are live models. The union is open-ended so
 *  new backends don't break the client. */
export type AiProvider = 'mock' | 'pollinations' | 'g4f' | 'ollama' | 'anthropic' | (string & {});

/** Brain-dump: turn a messy note into discrete issues. */
export interface BrainDumpRequest {
  text: string;
}

/** One issue proposed by a brain-dump. `depends_on` holds indices into the
 *  same `issues` array (an issue that must land before this one). */
export interface ProposedIssue {
  title: string;
  description: string;
  priority: IssuePriority;
  labels: string[];
  depends_on: number[];
}

export interface BrainDumpResponse {
  issues: ProposedIssue[];
  provider: AiProvider;
}

/** Smart triage: suggest priority, labels, and assignee for an issue. */
export interface TriageRequest {
  title: string;
  description?: string;
}

export interface TriageResponse {
  priority: IssuePriority;
  /** Suggested labels — always a subset of the workspace's existing labels. */
  labels: string[];
  /** A confirmed workspace member, or null when no one is a clear fit. */
  assignee_id: string | null;
  reasoning: string;
  provider: AiProvider;
}

/** "What's at risk": a grounded summary of what's slipping. */
export type RiskSeverity = 'low' | 'medium' | 'high';

export interface RiskClaim {
  claim: string;
  /** Issue ids this claim is grounded in — guaranteed to all exist. */
  issue_ids: string[];
  severity: RiskSeverity;
}

export interface RiskResponse {
  summary: string;
  risks: RiskClaim[];
  provider: AiProvider;
}

// --- GitHub integration (Phase 5) ------------------------------------------

/**
 * A project's GitHub repo link config. Mirrors the Rust `LinkView`: the webhook
 * secret is only present on the create/regenerate response (`putGithubLink`),
 * never on a plain read.
 */
export interface GithubLink {
  id: string;
  project_id: string;
  repo_full_name: string;
  /** `{n}` is the issue number; default `forge-{n}`. */
  ref_pattern: string;
  status_on_open: IssueStatus;
  status_on_merge: IssueStatus;
  ai_summary: boolean;
  has_secret: boolean;
  /** URL to register in the repo's webhook settings. */
  webhook_url: string;
  created_at: string;
  updated_at: string;
  /** Shown once, on create/regenerate. Paste into GitHub's webhook secret. */
  webhook_secret?: string;
}

export interface PutGithubLinkRequest {
  repo_full_name: string;
  ref_pattern?: string;
  status_on_open?: IssueStatus;
  status_on_merge?: IssueStatus;
  ai_summary?: boolean;
  regenerate_secret?: boolean;
}

/** One entry in an issue's activity feed (GitHub-driven and otherwise). */
export interface IssueActivity {
  id: string;
  issue_id: string;
  /** e.g. `github_pr_opened`, `github_pr_merged`, `github_pr_summary`, `github_commit`. */
  kind: string;
  message: string;
  url: string | null;
  actor: string | null;
  metadata: Record<string, unknown>;
  created_at: string;
}
