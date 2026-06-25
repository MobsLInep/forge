import {
  DEFAULT_API_BASE_URL,
  type AddMemberRequest,
  type ApiErrorBody,
  type AuthResponse,
  type BrainDumpRequest,
  type BrainDumpResponse,
  type Comment,
  type CommentRequest,
  type CreateIssueRequest,
  type CreateLabelRequest,
  type CreateProjectRequest,
  type CreateWorkspaceRequest,
  type GithubLink,
  type HealthResponse,
  type Issue,
  type IssueActivity,
  type IssueListFilter,
  type Label,
  type PutGithubLinkRequest,
  type LoginRequest,
  type MoveIssueRequest,
  type Project,
  type RegisterRequest,
  type RiskResponse,
  type SetIssueLabelsRequest,
  type TriageRequest,
  type TriageResponse,
  type UpdateIssueRequest,
  type UpdateLabelRequest,
  type UpdateProjectRequest,
  type UpdateWorkspaceRequest,
  type User,
  type Workspace,
  type WorkspaceMember,
} from './types.js';

/** Error thrown when the API returns a non-2xx response. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

/**
 * Typed client for the forge REST API. Construct one per session and call
 * `setToken` after sign-in; every subsequent request carries the bearer token.
 */
export class ForgeClient {
  private token: string | null = null;

  constructor(private readonly baseUrl: string = DEFAULT_API_BASE_URL) {}

  /** Set (or clear, with `null`) the bearer token used for authenticated calls. */
  setToken(token: string | null): void {
    this.token = token;
  }

  /** Build a fully-qualified URL for an API path. */
  url(path: string): string {
    const trimmed = path.startsWith('/') ? path : `/${path}`;
    return `${this.baseUrl}${trimmed}`;
  }

  /** Core request helper: serializes JSON, attaches auth, decodes the result. */
  private async request<T>(method: string, path: string, body?: unknown): Promise<T> {
    const headers: Record<string, string> = {};
    if (this.token) headers.Authorization = `Bearer ${this.token}`;
    if (body !== undefined) headers['Content-Type'] = 'application/json';

    const res = await fetch(this.url(path), {
      method,
      headers,
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });

    if (!res.ok) {
      let code = 'error';
      let message = `request failed: ${res.status}`;
      try {
        const parsed = (await res.json()) as ApiErrorBody;
        code = parsed.error.code;
        message = parsed.error.message;
      } catch {
        // Non-JSON error body; keep the status-based defaults.
      }
      throw new ApiError(res.status, code, message);
    }

    if (res.status === 204) return undefined as T;
    return (await res.json()) as T;
  }

  // --- Health --------------------------------------------------------------

  health(): Promise<HealthResponse> {
    return this.request<HealthResponse>('GET', '/health');
  }

  // --- Auth ----------------------------------------------------------------

  register(body: RegisterRequest): Promise<AuthResponse> {
    return this.request<AuthResponse>('POST', '/auth/register', body);
  }

  login(body: LoginRequest): Promise<AuthResponse> {
    return this.request<AuthResponse>('POST', '/auth/login', body);
  }

  me(): Promise<User> {
    return this.request<User>('GET', '/auth/me');
  }

  // --- Workspaces ----------------------------------------------------------

  listWorkspaces(): Promise<Workspace[]> {
    return this.request<Workspace[]>('GET', '/workspaces');
  }

  createWorkspace(body: CreateWorkspaceRequest): Promise<Workspace> {
    return this.request<Workspace>('POST', '/workspaces', body);
  }

  getWorkspace(wid: string): Promise<Workspace> {
    return this.request<Workspace>('GET', `/workspaces/${wid}`);
  }

  updateWorkspace(wid: string, body: UpdateWorkspaceRequest): Promise<Workspace> {
    return this.request<Workspace>('PATCH', `/workspaces/${wid}`, body);
  }

  deleteWorkspace(wid: string): Promise<void> {
    return this.request<void>('DELETE', `/workspaces/${wid}`);
  }

  listMembers(wid: string): Promise<WorkspaceMember[]> {
    return this.request<WorkspaceMember[]>('GET', `/workspaces/${wid}/members`);
  }

  addMember(wid: string, body: AddMemberRequest): Promise<WorkspaceMember> {
    return this.request<WorkspaceMember>('POST', `/workspaces/${wid}/members`, body);
  }

  // --- Projects ------------------------------------------------------------

  listProjects(wid: string): Promise<Project[]> {
    return this.request<Project[]>('GET', `/workspaces/${wid}/projects`);
  }

  createProject(wid: string, body: CreateProjectRequest): Promise<Project> {
    return this.request<Project>('POST', `/workspaces/${wid}/projects`, body);
  }

  getProject(wid: string, pid: string): Promise<Project> {
    return this.request<Project>('GET', `/workspaces/${wid}/projects/${pid}`);
  }

  updateProject(wid: string, pid: string, body: UpdateProjectRequest): Promise<Project> {
    return this.request<Project>('PATCH', `/workspaces/${wid}/projects/${pid}`, body);
  }

  deleteProject(wid: string, pid: string): Promise<void> {
    return this.request<void>('DELETE', `/workspaces/${wid}/projects/${pid}`);
  }

  // --- Issues --------------------------------------------------------------

  listIssues(wid: string, pid: string, filter?: IssueListFilter): Promise<Issue[]> {
    const params = new URLSearchParams();
    if (filter?.status) params.set('status', filter.status);
    if (filter?.assignee_id) params.set('assignee_id', filter.assignee_id);
    const qs = params.toString();
    const suffix = qs ? `?${qs}` : '';
    return this.request<Issue[]>('GET', `/workspaces/${wid}/projects/${pid}/issues${suffix}`);
  }

  createIssue(wid: string, pid: string, body: CreateIssueRequest): Promise<Issue> {
    return this.request<Issue>('POST', `/workspaces/${wid}/projects/${pid}/issues`, body);
  }

  getIssue(wid: string, pid: string, iid: string): Promise<Issue> {
    return this.request<Issue>('GET', `/workspaces/${wid}/projects/${pid}/issues/${iid}`);
  }

  updateIssue(wid: string, pid: string, iid: string, body: UpdateIssueRequest): Promise<Issue> {
    return this.request<Issue>('PATCH', `/workspaces/${wid}/projects/${pid}/issues/${iid}`, body);
  }

  moveIssue(wid: string, pid: string, iid: string, body: MoveIssueRequest): Promise<Issue> {
    return this.request<Issue>(
      'POST',
      `/workspaces/${wid}/projects/${pid}/issues/${iid}/move`,
      body,
    );
  }

  setIssueLabels(
    wid: string,
    pid: string,
    iid: string,
    body: SetIssueLabelsRequest,
  ): Promise<Issue> {
    return this.request<Issue>(
      'PUT',
      `/workspaces/${wid}/projects/${pid}/issues/${iid}/labels`,
      body,
    );
  }

  deleteIssue(wid: string, pid: string, iid: string): Promise<void> {
    return this.request<void>('DELETE', `/workspaces/${wid}/projects/${pid}/issues/${iid}`);
  }

  // --- Labels --------------------------------------------------------------

  listLabels(wid: string): Promise<Label[]> {
    return this.request<Label[]>('GET', `/workspaces/${wid}/labels`);
  }

  createLabel(wid: string, body: CreateLabelRequest): Promise<Label> {
    return this.request<Label>('POST', `/workspaces/${wid}/labels`, body);
  }

  updateLabel(wid: string, lid: string, body: UpdateLabelRequest): Promise<Label> {
    return this.request<Label>('PATCH', `/workspaces/${wid}/labels/${lid}`, body);
  }

  deleteLabel(wid: string, lid: string): Promise<void> {
    return this.request<void>('DELETE', `/workspaces/${wid}/labels/${lid}`);
  }

  // --- Comments ------------------------------------------------------------

  listComments(wid: string, pid: string, iid: string): Promise<Comment[]> {
    return this.request<Comment[]>(
      'GET',
      `/workspaces/${wid}/projects/${pid}/issues/${iid}/comments`,
    );
  }

  createComment(wid: string, pid: string, iid: string, body: CommentRequest): Promise<Comment> {
    return this.request<Comment>(
      'POST',
      `/workspaces/${wid}/projects/${pid}/issues/${iid}/comments`,
      body,
    );
  }

  updateComment(
    wid: string,
    pid: string,
    iid: string,
    cid: string,
    body: CommentRequest,
  ): Promise<Comment> {
    return this.request<Comment>(
      'PATCH',
      `/workspaces/${wid}/projects/${pid}/issues/${iid}/comments/${cid}`,
      body,
    );
  }

  deleteComment(wid: string, pid: string, iid: string, cid: string): Promise<void> {
    return this.request<void>(
      'DELETE',
      `/workspaces/${wid}/projects/${pid}/issues/${iid}/comments/${cid}`,
    );
  }

  // --- AI assist (Phase 4) -------------------------------------------------

  /** Turn a messy note into proposed issues for review (nothing is created). */
  brainDump(wid: string, pid: string, body: BrainDumpRequest): Promise<BrainDumpResponse> {
    return this.request<BrainDumpResponse>(
      'POST',
      `/workspaces/${wid}/projects/${pid}/ai/brain-dump`,
      body,
    );
  }

  /** Suggest priority, labels, and assignee for an issue (grounded). */
  triage(wid: string, pid: string, body: TriageRequest): Promise<TriageResponse> {
    return this.request<TriageResponse>('POST', `/workspaces/${wid}/projects/${pid}/ai/triage`, body);
  }

  /** Summarize what's at risk across the project's open issues (grounded). */
  risk(wid: string, pid: string): Promise<RiskResponse> {
    return this.request<RiskResponse>('POST', `/workspaces/${wid}/projects/${pid}/ai/risk`);
  }

  // --- GitHub integration (Phase 5) ----------------------------------------

  /** Read a project's GitHub link config (secret omitted). 404 if not linked. */
  getGithubLink(wid: string, pid: string): Promise<GithubLink> {
    return this.request<GithubLink>('GET', `/workspaces/${wid}/projects/${pid}/github`);
  }

  /**
   * Link (or update) a GitHub repo. The response includes the `webhook_secret`
   * to paste into the repo's webhook settings on first link / regenerate.
   */
  putGithubLink(wid: string, pid: string, body: PutGithubLinkRequest): Promise<GithubLink> {
    return this.request<GithubLink>('PUT', `/workspaces/${wid}/projects/${pid}/github`, body);
  }

  /** Unlink the project's GitHub repo. */
  deleteGithubLink(wid: string, pid: string): Promise<void> {
    return this.request<void>('DELETE', `/workspaces/${wid}/projects/${pid}/github`);
  }

  /** An issue's activity feed (GitHub commits/PRs, auto-transitions, summaries). */
  listIssueActivity(wid: string, pid: string, iid: string): Promise<IssueActivity[]> {
    return this.request<IssueActivity[]>(
      'GET',
      `/workspaces/${wid}/projects/${pid}/issues/${iid}/activity`,
    );
  }
}
