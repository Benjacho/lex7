import { Form, Head, router, usePage } from '@inertiajs/react';
import {
    Activity,
    ArrowUpRight,
    Building2,
    Check,
    ChevronDown,
    ChevronUp,
    Copy,
    KeyRound,
    Plus,
    Trash2,
    Users,
} from 'lucide-react';
import { useState } from 'react';
import { UsageChart, countCallsToday } from '../components/UsageChart';
import { SiteLayout } from '../layouts/SiteLayout';
import type {
    ApiKeyItem,
    DashboardMetrics,
    McpUsageLogItem,
    OrgMember,
    OrganizationSummary,
} from '../types/lex7';

interface DashboardProps {
    activeOrganization: OrganizationSummary | null;
    organizations: OrganizationSummary[];
    members: OrgMember[];
    apiKeys: ApiKeyItem[];
    metrics: DashboardMetrics;
    recentUsage: McpUsageLogItem[];
    newApiKey: string | null;
    mcpUrl: string;
    workosConfigured: boolean;
    mcpAuthRequired: boolean;
}

const TOOL_LABELS: Record<string, string> = {
    get_article: 'Verificación de artículos',
    verify_citations: 'Auditoría de citas',
    search_articles: 'Búsqueda normativa',
    resolve_norm: 'Resolución de normas',
    query_congreso: 'Proyectos del Congreso',
};

const SOURCE_LABELS: Record<string, string> = {
    workos_jwt: 'Claude / ChatGPT',
    api_key: 'Integración privada',
    public: 'Consulta directa',
};

function formatRelativeTime(iso?: string | null): string {
    if (!iso) return '';
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return '';
    const diffSec = Math.max(0, Math.floor((Date.now() - date.getTime()) / 1000));
    if (diffSec < 60) return 'ahora';
    const diffMin = Math.floor(diffSec / 60);
    if (diffMin < 60) return `hace ${diffMin} min`;
    const diffHr = Math.floor(diffMin / 60);
    if (diffHr < 24) return `hace ${diffHr} h`;
    return date.toLocaleDateString('es-PE', { day: 'numeric', month: 'short' });
}

export default function Dashboard({
    activeOrganization,
    organizations,
    members,
    apiKeys,
    metrics,
    recentUsage,
    newApiKey,
    mcpUrl,
    workosConfigured,
    mcpAuthRequired,
}: DashboardProps) {
    const page = usePage<{ status?: string | null }>();
    const status = page.props.status ?? null;

    const [copiedUrl, setCopiedUrl] = useState(false);
    const [copiedChatGpt, setCopiedChatGpt] = useState(false);
    const [copiedKey, setCopiedKey] = useState(false);
    const [showNewOrg, setShowNewOrg] = useState(false);
    const [showAuditLog, setShowAuditLog] = useState(false);

    const claudeDeepLink = `https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=lex7&connectorUrl=${encodeURIComponent(mcpUrl)}`;
    const callsToday = countCallsToday(metrics.timestamps);

    const copyText = async (value: string, setter: (v: boolean) => void) => {
        try {
            await navigator.clipboard.writeText(value);
            setter(true);
            setTimeout(() => setter(false), 1800);
        } catch {
            // Clipboard unavailable
        }
    };

    const handleOpenChatGpt = async () => {
        await copyText(mcpUrl, setCopiedChatGpt);
        window.open('https://chatgpt.com/#settings/Connectors', '_blank', 'noopener,noreferrer');
    };

    const handleSwitchOrg = (orgId: number) => {
        if (activeOrganization?.id === orgId) return;
        router.post(`/organizations/${orgId}/switch`);
    };

    const handleRevokeKey = (keyId: number) => {
        router.delete(`/api-keys/${keyId}`);
    };

    return (
        <SiteLayout>
            <Head title="Panel — lex7" />

            <section className="mx-auto max-w-[1280px] px-6 py-10 md:px-10 md:py-14">
                {/* Header + Organization Switcher */}
                <div className="flex flex-col justify-between gap-6 border-b border-[#E5E3DF] pb-7 md:flex-row md:items-end">
                    <div>
                        <div className="flex items-center gap-2.5">
                            <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                                Panel del estudio
                            </p>
                            <span className="inline-flex items-center gap-1.5 rounded-full bg-[#EFECE6] px-2.5 py-0.5 font-mono text-[10px] text-[#2E2C29]">
                                <span className="h-1.5 w-1.5 rounded-full bg-[#1F5E3B]" />
                                {workosConfigured
                                    ? 'Conexión segura activa'
                                    : mcpAuthRequired
                                      ? 'Acceso protegido'
                                      : 'Entorno de pruebas'}
                            </span>
                        </div>
                        <h1 className="mt-2 font-serif text-[36px] leading-[1.06] tracking-[-0.025em] text-[#0F0E0D] md:text-[42px]">
                            {activeOrganization?.name ?? 'Tu estudio'}
                        </h1>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        {organizations.map((org) => {
                            const isActive = activeOrganization?.id === org.id;
                            return (
                                <button
                                    key={org.id}
                                    type="button"
                                    onClick={() => handleSwitchOrg(org.id)}
                                    className={
                                        isActive
                                            ? 'inline-flex items-center gap-1.5 rounded bg-[#0F0E0D] px-3 py-2 text-xs font-medium text-[#FAFAF9]'
                                            : 'inline-flex items-center gap-1.5 rounded border border-[#D8D4CA] bg-white px-3 py-2 text-xs text-[#3A3834] transition-colors hover:border-[#0F0E0D]'
                                    }
                                >
                                    <Building2 className="h-3.5 w-3.5" strokeWidth={1.5} />
                                    <span>{org.name}</span>
                                    {org.role && (
                                        <span className="font-mono text-[10px] opacity-65">
                                            · {org.role}
                                        </span>
                                    )}
                                </button>
                            );
                        })}

                        <button
                            type="button"
                            onClick={() => setShowNewOrg((v) => !v)}
                            className="inline-flex items-center gap-1.5 rounded border border-dashed border-[#B8B3A8] px-3 py-2 text-xs text-[#5C5952] transition-colors hover:border-[#0F0E0D] hover:text-[#0F0E0D]"
                        >
                            <Plus className="h-3.5 w-3.5" strokeWidth={1.6} />
                            <span>Nueva organización</span>
                        </button>
                    </div>
                </div>

                {/* Flash banner */}
                {status && (
                    <div className="mt-6 rounded border border-[#D8D4CA] bg-[#F2F1F0] px-4 py-3 text-xs text-[#2E2C29]">
                        {status}
                    </div>
                )}

                {/* One-time API Key Reveal */}
                {newApiKey && (
                    <div className="mt-6 rounded border border-[#0F0E0D] bg-[#0F0E0D] p-5 text-[#FAFAF9]">
                        <div className="flex flex-col justify-between gap-3 md:flex-row md:items-center">
                            <div>
                                <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-white/60">
                                    Guarda esta clave ahora · solo se muestra una vez
                                </p>
                                <p className="mt-1.5 break-all font-mono text-sm text-[#FAFAF9]">
                                    {newApiKey}
                                </p>
                            </div>
                            <button
                                type="button"
                                onClick={() => copyText(newApiKey, setCopiedKey)}
                                className="inline-flex shrink-0 items-center gap-1.5 rounded bg-[#FAFAF9] px-3.5 py-2 font-mono text-xs font-medium text-[#0F0E0D] transition-colors hover:bg-white/85"
                            >
                                {copiedKey ? (
                                    <Check className="h-3.5 w-3.5" />
                                ) : (
                                    <Copy className="h-3.5 w-3.5" />
                                )}
                                {copiedKey ? 'Copiada' : 'Copiar clave'}
                            </button>
                        </div>
                    </div>
                )}

                {/* Inline New Organization Form */}
                {showNewOrg && (
                    <div className="mt-6 rounded border border-[#E5E3DF] bg-white p-5">
                        <Form
                            action="/organizations"
                            method="post"
                            resetOnSuccess
                            onSuccess={() => setShowNewOrg(false)}
                            className="flex flex-col gap-3 sm:flex-row sm:items-end"
                        >
                            {({ errors, processing }) => (
                                <>
                                    <div className="flex-1">
                                        <label
                                            htmlFor="org-name"
                                            className="block text-xs font-medium text-[#2E2C29]"
                                        >
                                            Nombre de la organización o área
                                        </label>
                                        <input
                                            id="org-name"
                                            name="name"
                                            type="text"
                                            required
                                            placeholder="Ej. Área Tributaria · Estudio Miranda"
                                            className="mt-1.5 w-full rounded border border-[#D8D4CA] bg-[#FAFAF9] px-3 py-2 text-sm text-[#0F0E0D] outline-none focus:border-[#0F0E0D] focus:bg-white"
                                        />
                                        {errors.name && (
                                            <p className="mt-1 text-xs text-[#991B1B]">
                                                {errors.name}
                                            </p>
                                        )}
                                    </div>
                                    <button
                                        type="submit"
                                        disabled={processing}
                                        className="rounded bg-[#0F0E0D] px-4 py-2 text-xs font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825] disabled:opacity-50"
                                    >
                                        {processing ? 'Creando...' : 'Crear organización'}
                                    </button>
                                </>
                            )}
                        </Form>
                    </div>
                )}

                {/* 1. Editorial KPI Strip */}
                <div className="mt-8 grid gap-px overflow-hidden rounded border border-[#E5E3DF] bg-[#E5E3DF] sm:grid-cols-2 lg:grid-cols-4">
                    <div className="bg-white p-6">
                        <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                            Verificaciones totales
                        </p>
                        <div className="mt-3 flex items-baseline justify-between gap-2">
                            <span className="font-serif text-[40px] leading-none tracking-[-0.02em] text-[#0F0E0D]">
                                {metrics.total_calls.toLocaleString('es-PE')}
                            </span>
                            <span className="rounded bg-[#F2F1F0] px-2 py-0.5 font-mono text-[10px] text-[#3A3834]">
                                +{callsToday} hoy
                            </span>
                        </div>
                        <p className="mt-2.5 text-[11px] text-[#7A766E]">
                            Normas y citas contrastadas
                        </p>
                    </div>

                    <div className="bg-white p-6">
                        <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                            Cobertura verificada
                        </p>
                        <div className="mt-3 flex items-baseline justify-between gap-2">
                            <span className="font-serif text-[40px] leading-none tracking-[-0.02em] text-[#0F0E0D]">
                                {metrics.success_rate.toFixed(1)}%
                            </span>
                            <span className="font-mono text-[10px] text-[#1F5E3B]">
                                {metrics.failed_calls === 0
                                    ? 'Sin incidencias'
                                    : `${metrics.failed_calls} incidencias`}
                            </span>
                        </div>
                        <p className="mt-2.5 text-[11px] text-[#7A766E]">
                            SPIJ consolidado y Congreso
                        </p>
                    </div>

                    <div className="bg-white p-6">
                        <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                            Tiempo de respuesta
                        </p>
                        <div className="mt-3 flex items-baseline justify-between gap-2">
                            <span className="font-serif text-[40px] leading-none tracking-[-0.02em] text-[#0F0E0D]">
                                {metrics.total_calls > 0 ? `${metrics.p50_latency_ms} ms` : '—'}
                            </span>
                            <span className="font-mono text-[10px] text-[#7A766E]">
                                {metrics.total_calls > 0
                                    ? `máx. habitual · ${metrics.p95_latency_ms} ms`
                                    : ''}
                            </span>
                        </div>
                        <p className="mt-2.5 text-[11px] text-[#7A766E]">
                            Consulta instantánea sobre SPIJ
                        </p>
                    </div>

                    <div className="bg-white p-6">
                        <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                            Equipo del estudio
                        </p>
                        <div className="mt-3 flex items-baseline justify-between gap-2">
                            <span className="font-serif text-[40px] leading-none tracking-[-0.02em] text-[#0F0E0D]">
                                {members.length}
                            </span>
                            <span className="font-mono text-[10px] text-[#5C5952]">
                                {apiKeys.length}{' '}
                                {apiKeys.length === 1 ? 'clave activa' : 'claves activas'}
                            </span>
                        </div>
                        <p className="mt-2.5 text-[11px] text-[#7A766E]">
                            {members.length === 1 ? 'Abogado conectado' : 'Miembros conectados'}
                        </p>
                    </div>
                </div>

                {/* 2. Metrics Row: 14-day Volume Chart + Breakdown by Tool & Channel */}
                <div className="mt-6 grid gap-6 lg:grid-cols-12">
                    {/* 14-day Activity Chart */}
                    <div className="rounded border border-[#E5E3DF] bg-white p-6 lg:col-span-7">
                        <div className="mb-5 flex flex-wrap items-baseline justify-between gap-2">
                            <div>
                                <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                                    Actividad · últimos 14 días
                                </p>
                                <h2 className="mt-1 font-serif text-2xl text-[#0F0E0D]">
                                    Verificaciones del estudio
                                </h2>
                            </div>
                            {metrics.source_breakdown.length > 0 && (
                                <div className="flex flex-wrap gap-2">
                                    {metrics.source_breakdown.map((s) => (
                                        <span
                                            key={s.source}
                                            className="rounded bg-[#FAFAF9] px-2.5 py-1 font-mono text-[10px] text-[#5C5952]"
                                        >
                                            {SOURCE_LABELS[s.source] ?? s.source}:{' '}
                                            <strong className="text-[#0F0E0D]">
                                                {s.share_pct}%
                                            </strong>
                                        </span>
                                    ))}
                                </div>
                            )}
                        </div>

                        {metrics.total_calls === 0 ? (
                            <div className="flex h-[210px] items-center justify-center rounded border border-dashed border-[#E5E3DF] bg-[#FAFAF9] text-xs text-[#7A766E]">
                                Conecta Claude o ChatGPT abajo para ver las métricas de uso en
                                tiempo real.
                            </div>
                        ) : (
                            <UsageChart timestamps={metrics.timestamps} days={14} />
                        )}
                    </div>

                    {/* Tool Breakdown + Top Consulted Norms */}
                    <div className="flex flex-col justify-between gap-6 rounded border border-[#E5E3DF] bg-white p-6 lg:col-span-5">
                        <div>
                            <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                                Tipo de consultas
                            </p>
                            <h2 className="mt-1 font-serif text-2xl text-[#0F0E0D]">
                                Qué verifica tu equipo
                            </h2>

                            {metrics.tool_breakdown.length === 0 ? (
                                <p className="mt-4 rounded bg-[#FAFAF9] px-3 py-5 text-center text-xs text-[#7A766E]">
                                    Sin consultas registradas todavía.
                                </p>
                            ) : (
                                <div className="mt-5 space-y-3.5">
                                    {metrics.tool_breakdown.map((row) => (
                                        <div key={row.tool}>
                                            <div className="flex items-baseline justify-between text-xs">
                                                <span className="font-medium text-[#0F0E0D]">
                                                    {TOOL_LABELS[row.tool] ?? row.tool}
                                                </span>
                                                <span className="font-mono text-[11px] text-[#5C5952]">
                                                    {row.count} · {row.share_pct}% ·{' '}
                                                    {row.avg_latency_ms} ms
                                                </span>
                                            </div>
                                            <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[#F2F1F0]">
                                                <div
                                                    className="h-full rounded-full bg-[#0F0E0D]"
                                                    style={{
                                                        width: `${Math.max(4, Math.min(100, row.share_pct))}%`,
                                                    }}
                                                />
                                            </div>
                                        </div>
                                    ))}
                                </div>
                            )}
                        </div>

                        {metrics.top_details.length > 0 && (
                            <div className="border-t border-[#EFECE6] pt-4">
                                <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                                    Normas más verificadas
                                </p>
                                <div className="mt-2.5 flex flex-wrap gap-1.5">
                                    {metrics.top_details.map((item) => (
                                        <span
                                            key={item.label}
                                            className="inline-flex items-center gap-1.5 rounded border border-[#E5E3DF] bg-[#FAFAF9] px-2.5 py-1 font-mono text-[11px] text-[#2E2C29]"
                                        >
                                            <span>{item.label}</span>
                                            <span className="text-[#8A867E]">×{item.count}</span>
                                        </span>
                                    ))}
                                </div>
                            </div>
                        )}
                    </div>
                </div>

                {/* 3. Workspace Operations: Connect + API Keys + Team */}
                <div className="mt-6 grid gap-6 lg:grid-cols-12">
                    {/* Left Column: Claude/ChatGPT + API Keys */}
                    <div className="space-y-6 lg:col-span-8">
                        {/* Connect to Claude & ChatGPT Card */}
                        <div className="rounded border border-[#E5E3DF] bg-white p-6">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <div>
                                    <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                                        Integración directa
                                    </p>
                                    <h2 className="mt-1 font-serif text-2xl text-[#0F0E0D]">
                                        Conecta Claude y ChatGPT
                                    </h2>
                                </div>
                            </div>

                            <div className="mt-5 flex flex-wrap items-center gap-2.5">
                                <a
                                    href={claudeDeepLink}
                                    target="_blank"
                                    rel="noreferrer"
                                    className="inline-flex items-center gap-2 rounded bg-[#0F0E0D] px-4 py-2.5 text-xs font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825]"
                                >
                                    <span>Conectar en Claude</span>
                                    <ArrowUpRight className="h-3.5 w-3.5" strokeWidth={1.6} />
                                </a>

                                <button
                                    type="button"
                                    onClick={handleOpenChatGpt}
                                    className="inline-flex items-center gap-2 rounded border border-[#0F0E0D] bg-white px-4 py-2.5 text-xs font-medium text-[#0F0E0D] transition-colors hover:bg-[#F2F1F0]"
                                >
                                    <span>
                                        {copiedChatGpt
                                            ? 'URL copiada · pega en ChatGPT'
                                            : 'Conectar en ChatGPT'}
                                    </span>
                                    <ArrowUpRight className="h-3.5 w-3.5" strokeWidth={1.6} />
                                </button>
                            </div>

                            <div className="mt-4 flex flex-col gap-2 sm:flex-row sm:items-center">
                                <div className="flex-1 overflow-x-auto rounded border border-[#E5E3DF] bg-[#FAFAF9] px-3.5 py-2 font-mono text-xs text-[#5C5952]">
                                    {mcpUrl}
                                </div>
                                <button
                                    type="button"
                                    onClick={() => copyText(mcpUrl, setCopiedUrl)}
                                    className="inline-flex items-center justify-center gap-1.5 rounded border border-[#D8D4CA] bg-white px-3.5 py-2 font-mono text-xs text-[#0F0E0D] transition-colors hover:border-[#0F0E0D]"
                                >
                                    {copiedUrl ? (
                                        <Check className="h-3.5 w-3.5" />
                                    ) : (
                                        <Copy className="h-3.5 w-3.5" />
                                    )}
                                    {copiedUrl ? 'Copiado' : 'Copiar URL'}
                                </button>
                            </div>

                            <p className="mt-3 text-[11px] leading-relaxed text-[#7A766E]">
                                <span className="font-medium text-[#0F0E0D]">Claude</span> abre el
                                diálogo prellenado con un clic (sincroniza web y desktop). En{' '}
                                <span className="font-medium text-[#0F0E0D]">ChatGPT</span>{' '}
                                copiamos la URL automáticamente para pegarla en Conectores.
                            </p>
                        </div>

                        {/* API Keys Card */}
                        <div className="rounded border border-[#E5E3DF] bg-white p-6">
                            <div className="flex items-center gap-2">
                                <KeyRound className="h-4 w-4 text-[#5C5952]" strokeWidth={1.6} />
                                <h2 className="font-serif text-2xl text-[#0F0E0D]">
                                    Claves de integración
                                </h2>
                            </div>
                            <p className="mt-1 text-xs text-[#5C5952]">
                                Para sistemas internos o flujos automatizados de{' '}
                                <span className="font-medium text-[#0F0E0D]">
                                    {activeOrganization?.name}
                                </span>
                                .
                            </p>

                            <Form
                                action="/api-keys"
                                method="post"
                                resetOnSuccess
                                className="mt-5 flex flex-col gap-3 sm:flex-row sm:items-start"
                            >
                                {({ errors, processing }) => (
                                    <>
                                        <div className="flex-1">
                                            <input
                                                name="name"
                                                type="text"
                                                required
                                                placeholder="Ej. Área Litigios · Automatización"
                                                className="w-full rounded border border-[#D8D4CA] bg-[#FAFAF9] px-3 py-2 text-sm text-[#0F0E0D] outline-none focus:border-[#0F0E0D] focus:bg-white"
                                            />
                                            {errors.name && (
                                                <p className="mt-1 text-xs text-[#991B1B]">
                                                    {errors.name}
                                                </p>
                                            )}
                                        </div>
                                        <button
                                            type="submit"
                                            disabled={processing}
                                            className="rounded bg-[#0F0E0D] px-4 py-2 text-xs font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825] disabled:opacity-50"
                                        >
                                            {processing ? 'Generando...' : 'Crear clave'}
                                        </button>
                                    </>
                                )}
                            </Form>

                            <div className="mt-5 overflow-x-auto">
                                {apiKeys.length === 0 ? (
                                    <p className="rounded bg-[#FAFAF9] px-4 py-5 text-center text-xs text-[#7A766E]">
                                        Aún no hay llaves activas en esta organización.
                                    </p>
                                ) : (
                                    <table className="w-full text-left text-xs">
                                        <thead>
                                            <tr className="border-b border-[#E5E3DF] font-mono text-[10px] uppercase tracking-[0.1em] text-[#7A766E]">
                                                <th className="pb-2.5 font-normal">Nombre</th>
                                                <th className="pb-2.5 font-normal">Prefijo</th>
                                                <th className="pb-2.5 font-normal">Último uso</th>
                                                <th className="pb-2.5 text-right font-normal">
                                                    Acción
                                                </th>
                                            </tr>
                                        </thead>
                                        <tbody className="divide-y divide-[#EFECE6]">
                                            {apiKeys.map((key) => (
                                                <tr key={key.id}>
                                                    <td className="py-3 font-medium text-[#0F0E0D]">
                                                        {key.name}
                                                    </td>
                                                    <td className="py-3 font-mono text-[#5C5952]">
                                                        {key.key_prefix}…
                                                    </td>
                                                    <td className="py-3 text-[#7A766E]">
                                                        {key.last_used_at
                                                            ? formatRelativeTime(key.last_used_at)
                                                            : 'Sin uso aún'}
                                                    </td>
                                                    <td className="py-3 text-right">
                                                        <button
                                                            type="button"
                                                            onClick={() => handleRevokeKey(key.id)}
                                                            className="inline-flex items-center gap-1 text-[#7A766E] transition-colors hover:text-[#991B1B]"
                                                        >
                                                            <Trash2 className="h-3.5 w-3.5" />
                                                            <span>Revocar</span>
                                                        </button>
                                                    </td>
                                                </tr>
                                            ))}
                                        </tbody>
                                    </table>
                                )}
                            </div>
                        </div>
                    </div>

                    {/* Right Column: Members + Collapsible Audit Trail */}
                    <div className="space-y-6 lg:col-span-4">
                        {/* Members Card */}
                        <div className="rounded border border-[#E5E3DF] bg-white p-6">
                            <div className="flex items-center justify-between">
                                <div className="flex items-center gap-2">
                                    <Users className="h-4 w-4 text-[#5C5952]" strokeWidth={1.6} />
                                    <h2 className="font-serif text-xl text-[#0F0E0D]">Miembros</h2>
                                </div>
                                <span className="font-mono text-[11px] text-[#7A766E]">
                                    {members.length}
                                </span>
                            </div>

                            <ul className="mt-4 divide-y divide-[#EFECE6]">
                                {members.map((m) => (
                                    <li
                                        key={m.id}
                                        className="flex items-center justify-between py-2.5"
                                    >
                                        <div className="min-w-0">
                                            <p className="truncate text-xs font-medium text-[#0F0E0D]">
                                                {m.name}
                                            </p>
                                            <p className="truncate text-[11px] text-[#7A766E]">
                                                {m.email}
                                            </p>
                                        </div>
                                        <span className="ml-2 shrink-0 rounded bg-[#F2F1F0] px-2 py-0.5 font-mono text-[10px] text-[#4A4741]">
                                            {m.role}
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        </div>

                        {/* Compact Collapsible Audit Trail (secondary to metrics) */}
                        <div className="rounded border border-[#E5E3DF] bg-white p-6">
                            <button
                                type="button"
                                onClick={() => setShowAuditLog((v) => !v)}
                                className="flex w-full items-center justify-between text-left"
                            >
                                <div className="flex items-center gap-2">
                                    <Activity
                                        className="h-4 w-4 text-[#5C5952]"
                                        strokeWidth={1.6}
                                    />
                                    <div>
                                        <h2 className="font-serif text-xl leading-none text-[#0F0E0D]">
                                            Historial de verificaciones
                                        </h2>
                                        <p className="mt-1 text-[11px] text-[#7A766E]">
                                            {recentUsage.length === 0
                                                ? 'Sin consultas aún'
                                                : `Últimas ${recentUsage.length} consultas`}
                                        </p>
                                    </div>
                                </div>
                                {showAuditLog ? (
                                    <ChevronUp className="h-4 w-4 text-[#7A766E]" />
                                ) : (
                                    <ChevronDown className="h-4 w-4 text-[#7A766E]" />
                                )}
                            </button>

                            {showAuditLog && recentUsage.length > 0 && (
                                <ul className="mt-4 divide-y divide-[#EFECE6] border-t border-[#EFECE6] pt-2">
                                    {recentUsage.map((log) => {
                                        const toolKey = log.tool_name ?? log.method;
                                        const label = TOOL_LABELS[toolKey] ?? toolKey;
                                        const source =
                                            SOURCE_LABELS[log.auth_kind] ?? log.auth_kind;
                                        const relTime = formatRelativeTime(log.created_at);

                                        return (
                                            <li
                                                key={log.id}
                                                className="flex items-start justify-between gap-3 py-2.5 last:pb-0"
                                            >
                                                <div className="flex min-w-0 items-start gap-2">
                                                    <span
                                                        className={
                                                            log.ok
                                                                ? 'mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-[#1F5E3B]'
                                                                : 'mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-[#991B1B]'
                                                        }
                                                    />
                                                    <div className="min-w-0">
                                                        <p className="truncate text-xs font-medium text-[#0F0E0D]">
                                                            {label}
                                                        </p>
                                                        {log.detail && (
                                                            <p className="mt-0.5 truncate font-mono text-[10px] text-[#4A4741]">
                                                                {log.detail}
                                                            </p>
                                                        )}
                                                        <p className="mt-0.5 text-[10px] text-[#8A867E]">
                                                            {source}
                                                            {relTime ? ` · ${relTime}` : ''}
                                                        </p>
                                                    </div>
                                                </div>

                                                <span className="shrink-0 font-mono text-[10px] text-[#5C5952]">
                                                    {log.latency_ms} ms
                                                </span>
                                            </li>
                                        );
                                    })}
                                </ul>
                            )}
                        </div>
                    </div>
                </div>
            </section>
        </SiteLayout>
    );
}
