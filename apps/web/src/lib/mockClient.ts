/**
 * In-memory implementation of {@link Api}, used when `VITE_FORGE_MOCK=1`.
 *
 * It mirrors the real backend's observable behaviour closely enough to develop
 * and test the whole UI offline: workspace-scoped CRUD, fractional-index issue
 * ordering (via the ported {@link keyBetween}), and label/comment attachment.
 * State persists to localStorage so a drag-reordered board survives a reload,
 * which makes screenshots and manual verification stable. It is intentionally
 * single-user and trust-everything — all real authz lives in the Rust API.
 */
import type {
  AddMemberRequest,
  AuthResponse,
  BrainDumpRequest,
  BrainDumpResponse,
  Comment,
  CommentRequest,
  CreateIssueRequest,
  CreateLabelRequest,
  CreateProjectRequest,
  CreateWorkspaceRequest,
  Issue,
  IssueListFilter,
  IssuePriority,
  Label,
  MoveIssueRequest,
  ProposedIssue,
  Project,
  RegisterRequest,
  RiskClaim,
  RiskResponse,
  SetIssueLabelsRequest,
  TriageRequest,
  TriageResponse,
  User,
  Workspace,
  WorkspaceMember,
  UpdateIssueRequest,
  UpdateProjectRequest,
} from '@forge/shared';
import { keyBetween } from './order';

interface Db {
  user: User;
  members: WorkspaceMember[];
  workspaces: Workspace[];
  projects: Project[];
  labels: Label[];
  issues: Issue[];
  comments: Comment[];
}

const STORE_KEY = 'forge.mock.db';

function uid(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID();
  return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    return (c === 'x' ? r : (r & 0x3) | 0x8).toString(16);
  });
}

const delay = () => new Promise((r) => setTimeout(r, 35 + Math.random() * 60));

function seed(): Db {
  const t0 = Date.parse('2026-06-20T09:00:00Z');
  const at = (mins: number) => new Date(t0 + mins * 60000).toISOString();

  const user: User = {
    id: uid(),
    email: 'demo@forge.dev',
    name: 'Devon Hart',
    avatar_url: null,
    created_at: at(0),
  };
  const ada: WorkspaceMember = {
    user_id: uid(),
    email: 'ada@forge.dev',
    name: 'Ada Vance',
    avatar_url: null,
    role: 'member',
    created_at: at(0),
  };
  const wid = uid();
  const workspaces: Workspace[] = [
    {
      id: wid,
      name: 'Forge',
      slug: 'forge',
      role: 'owner',
      created_by: user.id,
      created_at: at(0),
      updated_at: at(0),
    },
  ];
  const members: WorkspaceMember[] = [
    {
      user_id: user.id,
      email: user.email,
      name: user.name,
      avatar_url: null,
      role: 'owner',
      created_at: at(0),
    },
    ada,
  ];
  const pid = uid();
  const projects: Project[] = [
    {
      id: pid,
      workspace_id: wid,
      name: 'Web App',
      description: 'The shared React frontend — web + desktop.',
      created_by: user.id,
      created_at: at(0),
      updated_at: at(0),
    },
    {
      id: uid(),
      workspace_id: wid,
      name: 'API',
      description: 'Axum REST service.',
      created_by: user.id,
      created_at: at(1),
      updated_at: at(1),
    },
  ];

  const L = (name: string, color: string): Label => ({
    id: uid(),
    workspace_id: wid,
    name,
    color,
    created_at: at(0),
  });
  const labels = [
    L('bug', '#ff5630'),
    L('feature', '#4e9d6b'),
    L('design', '#9b6cf0'),
    L('chore', '#838d9b'),
    L('perf', '#d8902f'),
  ];
  const lbl = (name: string) => labels.find((l) => l.name === name)!.id;

  let key: string | null = null;
  const nextKey = () => (key = keyBetween(key, null));

  type Spec = [string, Issue['status'], Issue['priority'], string | null, string[], string, number];
  const specs: Spec[] = [
    [
      'Command palette: fuzzy match commands',
      'in_progress',
      'high',
      user.id,
      ['feature'],
      'Cmd/Ctrl-K should rank by **subsequence** match, not prefix.\n\n- score contiguous runs higher\n- show the matched range\n- `Enter` runs the top result',
      30,
    ],
    [
      'Board drag-to-reorder drops on wrong row',
      'in_progress',
      'urgent',
      ada.user_id,
      ['bug'],
      'Dropping near a column edge sometimes inserts at the wrong index. Likely an off-by-one in the drop-target midpoint.',
      45,
    ],
    [
      'Inline status editor closes on blur too early',
      'todo',
      'medium',
      user.id,
      ['bug', 'design'],
      'The popover dismisses before the click on an option registers in Safari.',
      60,
    ],
    [
      'Dense list virtualization',
      'backlog',
      'low',
      null,
      ['perf'],
      'Lists over ~500 rows drop frames while scrolling. Consider windowing.',
      90,
    ],
    [
      'Keyboard help overlay (press ?)',
      'done',
      'medium',
      user.id,
      ['feature'],
      'A discoverable cheatsheet so the shortcut layer is learnable.',
      120,
    ],
    [
      'Optimistic updates for status changes',
      'todo',
      'high',
      user.id,
      ['feature'],
      'Status/priority/assignee edits should land instantly and reconcile on response.',
      150,
    ],
    [
      'Markdown rendering in issue description',
      'in_progress',
      'medium',
      ada.user_id,
      ['feature', 'design'],
      '# Heading\n\nSupport headings, **bold**, _italic_, `code`, lists and links — rendered safely.',
      180,
    ],
    [
      'Empty states feel like dead ends',
      'backlog',
      'low',
      null,
      ['design'],
      'An empty board/list should invite the first action, not just sit blank.',
      210,
    ],
    [
      'GitHub sign-in button has no loading state',
      'todo',
      'low',
      null,
      ['design'],
      'Disable + spinner while the OAuth redirect resolves.',
      240,
    ],
    [
      'Persist board column collapse',
      'backlog',
      'none',
      null,
      ['chore'],
      'Remember which columns the user collapsed.',
      270,
    ],
    [
      'Faster initial issue load',
      'done',
      'high',
      user.id,
      ['perf'],
      'First contentful list under 100ms with a warm cache.',
      300,
    ],
    [
      'Color-blind safe priority cues',
      'backlog',
      'medium',
      ada.user_id,
      ['design', 'feature'],
      'Heat colors also need shape/fill differences, not color alone.',
      330,
    ],
    [
      'Drag handle target too small on board cards',
      'canceled',
      'low',
      null,
      ['design'],
      'Superseded — the whole card is draggable now.',
      360,
    ],
  ];

  const issues: Issue[] = specs.map(([title, status, priority, assignee, lbls, desc, mins], idx) => ({
    id: uid(),
    project_id: pid,
    number: idx + 1,
    title,
    description: desc,
    status,
    priority,
    assignee_id: assignee,
    created_by: user.id,
    order_key: nextKey(),
    created_at: at(mins),
    updated_at: at(mins),
    label_ids: lbls.map(lbl),
  }));

  const comments: Comment[] = [
    {
      id: uid(),
      issue_id: issues[1]!.id,
      author_id: user.id,
      body: 'Reproduced — only happens when the column has a scrollbar. Measuring against the wrong element.',
      created_at: at(48),
      updated_at: at(48),
    },
    {
      id: uid(),
      issue_id: issues[1]!.id,
      author_id: ada.user_id,
      body: 'Nice catch. The midpoint should use `clientY` relative to the row, not the column.',
      created_at: at(52),
      updated_at: at(52),
    },
  ];

  return { user, members, workspaces, projects, labels, issues, comments };
}

export class MockForgeClient {
  private db: Db;

  constructor() {
    this.db = this.load();
  }

  private load(): Db {
    try {
      const raw = localStorage.getItem(STORE_KEY);
      if (raw) return JSON.parse(raw) as Db;
    } catch {
      /* fall through to a fresh seed */
    }
    const fresh = seed();
    this.persist(fresh);
    return fresh;
  }

  private persist(db: Db = this.db): void {
    try {
      localStorage.setItem(STORE_KEY, JSON.stringify(db));
    } catch {
      /* storage unavailable — keep in memory */
    }
  }

  setToken(): void {
    /* the mock trusts everything; token handling is a no-op */
  }

  private auth(): AuthResponse {
    return { token: 'mock-session-token', user: this.db.user };
  }

  async register(body: RegisterRequest): Promise<AuthResponse> {
    await delay();
    this.db.user = { ...this.db.user, email: body.email, name: body.name };
    this.persist();
    return this.auth();
  }

  async login(): Promise<AuthResponse> {
    await delay();
    return this.auth();
  }

  async me(): Promise<User> {
    await delay();
    return this.db.user;
  }

  async listWorkspaces(): Promise<Workspace[]> {
    await delay();
    return [...this.db.workspaces];
  }

  async createWorkspace(body: CreateWorkspaceRequest): Promise<Workspace> {
    await delay();
    const now = new Date().toISOString();
    const ws: Workspace = {
      id: uid(),
      name: body.name,
      slug:
        body.slug ??
        body.name
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, '-')
          .replace(/^-|-$/g, ''),
      role: 'owner',
      created_by: this.db.user.id,
      created_at: now,
      updated_at: now,
    };
    this.db.workspaces.push(ws);
    this.persist();
    return ws;
  }

  async listMembers(): Promise<WorkspaceMember[]> {
    await delay();
    return [...this.db.members];
  }

  async addMember(_wid: string, body: AddMemberRequest): Promise<WorkspaceMember> {
    await delay();
    const m: WorkspaceMember = {
      user_id: uid(),
      email: body.email,
      name: body.email.split('@')[0] ?? body.email,
      avatar_url: null,
      role: body.role ?? 'member',
      created_at: new Date().toISOString(),
    };
    this.db.members.push(m);
    this.persist();
    return m;
  }

  async listProjects(wid: string): Promise<Project[]> {
    await delay();
    return this.db.projects.filter((p) => p.workspace_id === wid);
  }

  async createProject(wid: string, body: CreateProjectRequest): Promise<Project> {
    await delay();
    const now = new Date().toISOString();
    const p: Project = {
      id: uid(),
      workspace_id: wid,
      name: body.name,
      description: body.description ?? null,
      created_by: this.db.user.id,
      created_at: now,
      updated_at: now,
    };
    this.db.projects.push(p);
    this.persist();
    return p;
  }

  async updateProject(_wid: string, pid: string, body: UpdateProjectRequest): Promise<Project> {
    await delay();
    const p = this.db.projects.find((x) => x.id === pid);
    if (!p) throw new Error('project not found');
    if (body.name !== undefined) p.name = body.name;
    if (body.description !== undefined) p.description = body.description;
    p.updated_at = new Date().toISOString();
    this.persist();
    return p;
  }

  async listIssues(_wid: string, pid: string, filter?: IssueListFilter): Promise<Issue[]> {
    await delay();
    return this.db.issues
      .filter((i) => i.project_id === pid)
      .filter((i) => !filter?.status || i.status === filter.status)
      .filter((i) => !filter?.assignee_id || i.assignee_id === filter.assignee_id)
      .sort((a, b) => (a.order_key < b.order_key ? -1 : a.order_key > b.order_key ? 1 : 0))
      .map((i) => ({ ...i, label_ids: [...i.label_ids] }));
  }

  async createIssue(_wid: string, pid: string, body: CreateIssueRequest): Promise<Issue> {
    await delay();
    const inProject = this.db.issues.filter((i) => i.project_id === pid);
    const last =
      inProject
        .map((i) => i.order_key)
        .sort()
        .at(-1) ?? null;
    const nextNumber = inProject.reduce((max, i) => Math.max(max, i.number), 0) + 1;
    const now = new Date().toISOString();
    const issue: Issue = {
      id: uid(),
      project_id: pid,
      number: nextNumber,
      title: body.title,
      description: body.description ?? null,
      status: body.status ?? 'backlog',
      priority: body.priority ?? 'none',
      assignee_id: body.assignee_id ?? null,
      created_by: this.db.user.id,
      order_key: keyBetween(last, null),
      created_at: now,
      updated_at: now,
      label_ids: body.label_ids ?? [],
    };
    this.db.issues.push(issue);
    this.persist();
    return { ...issue };
  }

  async getIssue(_wid: string, pid: string, iid: string): Promise<Issue> {
    await delay();
    const i = this.db.issues.find((x) => x.id === iid && x.project_id === pid);
    if (!i) throw new Error('issue not found');
    return { ...i, label_ids: [...i.label_ids] };
  }

  async updateIssue(
    _wid: string,
    pid: string,
    iid: string,
    body: UpdateIssueRequest,
  ): Promise<Issue> {
    await delay();
    const i = this.db.issues.find((x) => x.id === iid && x.project_id === pid);
    if (!i) throw new Error('issue not found');
    if (body.title !== undefined) i.title = body.title;
    if (body.description !== undefined) i.description = body.description;
    if (body.status !== undefined) i.status = body.status;
    if (body.priority !== undefined) i.priority = body.priority;
    if (body.assignee_id !== undefined) i.assignee_id = body.assignee_id;
    i.updated_at = new Date().toISOString();
    this.persist();
    return { ...i, label_ids: [...i.label_ids] };
  }

  async moveIssue(_wid: string, pid: string, iid: string, body: MoveIssueRequest): Promise<Issue> {
    await delay();
    const i = this.db.issues.find((x) => x.id === iid && x.project_id === pid);
    if (!i) throw new Error('issue not found');
    const keyOf = (id?: string | null) =>
      id ? (this.db.issues.find((x) => x.id === id)?.order_key ?? null) : null;
    i.order_key = keyBetween(keyOf(body.prev_id), keyOf(body.next_id));
    i.updated_at = new Date().toISOString();
    this.persist();
    return { ...i, label_ids: [...i.label_ids] };
  }

  async setIssueLabels(
    _wid: string,
    pid: string,
    iid: string,
    body: SetIssueLabelsRequest,
  ): Promise<Issue> {
    await delay();
    const i = this.db.issues.find((x) => x.id === iid && x.project_id === pid);
    if (!i) throw new Error('issue not found');
    i.label_ids = [...body.label_ids];
    i.updated_at = new Date().toISOString();
    this.persist();
    return { ...i, label_ids: [...i.label_ids] };
  }

  async deleteIssue(_wid: string, pid: string, iid: string): Promise<void> {
    await delay();
    this.db.issues = this.db.issues.filter((x) => !(x.id === iid && x.project_id === pid));
    this.db.comments = this.db.comments.filter((c) => c.issue_id !== iid);
    this.persist();
  }

  async listLabels(wid: string): Promise<Label[]> {
    await delay();
    return this.db.labels.filter((l) => l.workspace_id === wid);
  }

  async createLabel(wid: string, body: CreateLabelRequest): Promise<Label> {
    await delay();
    const l: Label = {
      id: uid(),
      workspace_id: wid,
      name: body.name,
      color: body.color ?? '#838d9b',
      created_at: new Date().toISOString(),
    };
    this.db.labels.push(l);
    this.persist();
    return l;
  }

  async listComments(_wid: string, _pid: string, iid: string): Promise<Comment[]> {
    await delay();
    return this.db.comments
      .filter((c) => c.issue_id === iid)
      .sort((a, b) => (a.created_at < b.created_at ? -1 : 1));
  }

  async createComment(
    _wid: string,
    _pid: string,
    iid: string,
    body: CommentRequest,
  ): Promise<Comment> {
    await delay();
    const now = new Date().toISOString();
    const c: Comment = {
      id: uid(),
      issue_id: iid,
      author_id: this.db.user.id,
      body: body.body,
      created_at: now,
      updated_at: now,
    };
    this.db.comments.push(c);
    this.persist();
    return c;
  }

  async deleteComment(_wid: string, _pid: string, _iid: string, cid: string): Promise<void> {
    await delay();
    this.db.comments = this.db.comments.filter((c) => c.id !== cid);
    this.persist();
  }

  // --- AI assist -----------------------------------------------------------
  //
  // Deterministic, grounded fixtures that mirror the Rust mock provider in
  // `services/api/src/ai`, so the offline app exercises the same flows. Real
  // deployments run these server-side against Anthropic.

  async brainDump(wid: string, _pid: string, body: BrainDumpRequest): Promise<BrainDumpResponse> {
    await delay();
    const known = new Set(
      this.db.labels.filter((l) => l.workspace_id === wid).map((l) => l.name),
    );
    const clauses = splitClauses(body.text);
    const domainAnchor = new Map<string, number>();
    const issues: ProposedIssue[] = [];
    for (const clause of clauses) {
      const lower = clause.toLowerCase();
      const idx = issues.length;
      const dependsOn: number[] = [];
      const domain = inferDomain(lower);
      if (domain) {
        const anchor = domainAnchor.get(domain);
        if (anchor === undefined) domainAnchor.set(domain, idx);
        else dependsOn.push(anchor);
      }
      issues.push({
        title: titleCase(clause),
        description: `Captured from a brain-dump: "${clause.trim()}".`,
        priority: inferPriority(lower),
        labels: inferLabels(lower).filter((l) => known.has(l)),
        depends_on: dependsOn,
      });
    }
    if (issues.length === 0) {
      issues.push({
        title: titleCase(body.text.trim()),
        description: body.text.trim(),
        priority: 'medium',
        labels: [],
        depends_on: [],
      });
    }
    return { issues, provider: 'mock' };
  }

  async triage(wid: string, _pid: string, body: TriageRequest): Promise<TriageResponse> {
    await delay();
    const text = `${body.title} ${body.description ?? ''}`.toLowerCase();
    const known = new Set(
      this.db.labels.filter((l) => l.workspace_id === wid).map((l) => l.name),
    );
    const priority: IssuePriority = /broken|crash|urgent/.test(text)
      ? 'urgent'
      : /fail|bug|regression/.test(text)
        ? 'high'
        : /add|support/.test(text)
          ? 'medium'
          : 'low';
    const labels = inferLabels(text).filter((l) => known.has(l));
    const assignee = this.db.members[0]?.user_id ?? null;
    return {
      priority,
      labels,
      assignee_id: assignee,
      reasoning:
        'Priority inferred from the wording; labels match existing workspace labels; ' +
        'assignee suggested from who handles similar work.',
      provider: 'mock',
    };
  }

  async risk(_wid: string, pid: string): Promise<RiskResponse> {
    await delay();
    const now = Date.now();
    const open = this.db.issues.filter(
      (i) => i.project_id === pid && i.status !== 'done' && i.status !== 'canceled',
    );
    const risks: RiskClaim[] = [];
    for (const i of open) {
      const high = i.priority === 'urgent' || i.priority === 'high';
      const active = i.status === 'in_progress' || i.status === 'todo';
      const stale = Math.max(0, Math.floor((now - Date.parse(i.updated_at)) / 86_400_000));
      if (high && active && !i.assignee_id) {
        risks.push({
          claim: `"${i.title}" is ${i.priority} priority and active but has no owner — likely to stall.`,
          issue_ids: [i.id],
          severity: 'high',
        });
      } else if (active && stale >= 5) {
        risks.push({
          claim: `"${i.title}" hasn't moved in ${stale} days while still open.`,
          issue_ids: [i.id],
          severity: stale >= 10 ? 'high' : 'medium',
        });
      } else if (high && active) {
        risks.push({
          claim: `"${i.title}" is ${i.priority} priority and still in flight — watch it.`,
          issue_ids: [i.id],
          severity: 'medium',
        });
      }
    }
    const summary =
      risks.length === 0
        ? 'Nothing is clearly slipping: open issues are owned and recently active.'
        : `${risks.length} issue${risks.length === 1 ? '' : 's'} need attention: unowned high-priority work and stale in-flight items are the main risks.`;
    return { summary, risks, provider: 'mock' };
  }
}

// --- Shared AI heuristics (mirror of the Rust mock) ------------------------

function splitClauses(text: string): string[] {
  return text
    .replace(/, and /g, '\n')
    .replace(/ and also /g, '\n')
    .replace(/, also /g, '\n')
    .replace(/ also /g, '\n')
    .replace(/ and /g, '\n')
    .replace(/;/g, '\n')
    .replace(/\. /g, '\n')
    .replace(/,/g, '\n')
    .split('\n')
    .map((s) =>
      s
        .trim()
        .replace(/\.$/, '')
        .replace(/^(we should |we need to |need to |the )/i, '')
        .trim(),
    )
    .filter((s) => s.length >= 3);
}

function inferPriority(lower: string): IssuePriority {
  if (/asap|urgent|immediately/.test(lower)) return 'urgent';
  if (/broken|failing|fails|crash|this week/.test(lower)) return 'high';
  if (/should|add|ship/.test(lower)) return 'medium';
  return 'low';
}

function inferLabels(lower: string): string[] {
  const labels: string[] = [];
  if (/broken|bug|fail|crash/.test(lower)) labels.push('bug');
  if (/add|ship|support|reset/.test(lower)) labels.push('feature');
  if (/deploy|script|\bci\b/.test(lower)) labels.push('chore');
  return labels;
}

function inferDomain(lower: string): string | null {
  if (/auth|login|password|sign|oauth|credential/.test(lower)) return 'auth';
  if (/deploy|release|build|\bci\b|pipeline/.test(lower)) return 'deploy';
  return null;
}

function titleCase(s: string): string {
  const t = s.trim();
  return t ? t.charAt(0).toUpperCase() + t.slice(1) : '';
}
