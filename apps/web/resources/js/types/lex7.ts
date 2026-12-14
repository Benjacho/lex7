export interface SnapshotMeta {
    snapshot_date: string;
    source: string;
    laws_count: number;
    articles_count: number;
    verbatim_articles_count: number;
    congreso_findings_count: number;
}

export interface TrackSummary {
    track: string;
    total: number;
    passed: number;
    pass_rate: number;
}

export interface IndexRow {
    model: string;
    mode: string;
    total_cases: number;
    passed_cases: number;
    pass_rate: number;
    verdict_accuracy: number | null;
    false_valid_total: number;
    avg_quote_fidelity: number | null;
    citation_error_rate: number;
    static_pass_rate: number | null;
    reform_2026_pass_rate: number | null;
    live_congreso_pass_rate: number | null;
    spij_pure_pass_rate?: number | null;
    formal_congreso_pass_rate?: number | null;
    out_of_index_pass_rate?: number | null;
    avg_latency_ms: number;
    p50_latency_ms: number;
    total_cost_usd: number;
    cost_per_100_usd: number;
    by_track: TrackSummary[];
}

export interface LeaderboardPayload {
    benchmark: string;
    meta: SnapshotMeta;
    rows: IndexRow[];
}

export interface ShaSum {
    hash: string;
    file: string;
}

export interface LeanTheoremRef {
    name: string;
    file?: string | null;
    line?: number | null;
    github_url?: string | null;
}

export interface ArticleFinding {
    id: string;
    origin: string;
    kind: string;
    severity: string;
    title: string;
    summary: string;
    impact?: string | null;
    quote?: string | null;
    theorems: LeanTheoremRef[];
}

export interface RefCheckResult {
    status: 'in_force' | 'repealed' | 'missing' | 'unverifiable';
    reason: string;
    law_id: string;
    law_title: string;
    law_status: string;
    replaced_by?: string | null;
    article: string;
    spij_id: string;
    spij_url: string;
    max_num: number;
    index_complete: boolean;
    heading?: string | null;
    text?: string | null;
    findings: ArticleFinding[];
    explanation: string;
}

export interface VerifiedCitation {
    law_id: string;
    article: string;
    status: 'in_force' | 'repealed' | 'missing' | 'unverifiable';
    quote: string;
    spij_url: string;
}

export interface CitationIssue {
    level: 'critical' | 'warning';
    kind: string;
    title: string;
    quote: string;
    law_id?: string | null;
    article?: string | null;
    explanation: string;
    suggestion?: string | null;
    spij_url?: string | null;
}

export interface VerifyReport {
    snapshot: string;
    critical_count: number;
    warning_count: number;
    live_citations_count: number;
    unverifiable_count: number;
    issues: CitationIssue[];
    verified: VerifiedCitation[];
}

export interface SearchHit {
    law_id: string;
    law_title: string;
    art_num: string;
    status: string;
    heading: string;
    snippet: string;
    spij_url: string;
    rank: number;
}

export interface NormSummary {
    id: string;
    title: string;
    short_name: string;
    spij_id: string;
    spij_url: string;
    status: string;
    replaced_by?: string | null;
    max_num: number;
    index_complete: boolean;
    aliases: string[];
}

export interface AuthUser {
    id: number;
    name: string;
    email: string;
    workos_user_id?: string | null;
    avatar_url?: string | null;
    current_organization_id?: number | null;
}

export interface OrganizationSummary {
    id: number;
    name: string;
    slug: string;
    plan: string;
    role?: string;
    workos_org_id?: string | null;
}

export interface OrgMember {
    id: number;
    name: string;
    email: string;
    role: string;
}

export interface ApiKeyItem {
    id: number;
    organization_id: number;
    user_id: number;
    name: string;
    key_prefix: string;
    last_used_at?: string | null;
    revoked_at?: string | null;
    created_at?: string | null;
}

export interface McpUsageLogItem {
    id: number;
    organization_id?: number | null;
    user_id?: number | null;
    auth_kind: string;
    method: string;
    tool_name?: string | null;
    detail?: string | null;
    latency_ms: number;
    ok: boolean;
    created_at?: string | null;
}

export interface ToolMetricRow {
    tool: string;
    count: number;
    share_pct: number;
    avg_latency_ms: number;
}

export interface SourceMetricRow {
    source: string;
    count: number;
    share_pct: number;
}

export interface TopDetailRow {
    label: string;
    count: number;
}

export interface DashboardMetrics {
    total_calls: number;
    success_rate: number;
    failed_calls: number;
    p50_latency_ms: number;
    p95_latency_ms: number;
    tool_breakdown: ToolMetricRow[];
    source_breakdown: SourceMetricRow[];
    top_details: TopDetailRow[];
    timestamps: string[];
}
