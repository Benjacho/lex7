import { Form, Head, router, usePage } from '@inertiajs/react';
import { ArrowUpRight, Building2, Check, Copy, KeyRound, Plus, Trash2, Users } from 'lucide-react';
import { useState } from 'react';
import { SiteLayout } from '../layouts/SiteLayout';
import type {
    ApiKeyItem,
    McpUsageLogItem,
    OrgMember,
    OrganizationSummary,
} from '../types/lex7';

interface DashboardProps {
    activeOrganization: OrganizationSummary | null;
    organizations: OrganizationSummary[];
    members: OrgMember[];
    apiKeys: ApiKeyItem[];
    recentUsage: McpUsageLogItem[];
    newApiKey: string | null;
    mcpUrl: string;
    workosConfigured: boolean;
    mcpAuthRequired: boolean;
}

export default function Dashboard({
    activeOrganization,
    organizations,
    members,
    apiKeys,
    recentUsage,
    newApiKey,
    mcpUrl,
    workosConfigured,
    mcpAuthRequired,
}: DashboardProps) {
    const page = usePage<{ status?: string | null }>();
    const status = page.props.status ?? null;

    const [copiedUrl, setCopiedUrl] = useState(false);
    const [copiedClaude, setCopiedClaude] = useState(false);
    const [copiedChatGpt, setCopiedChatGpt] = useState(false);
    const [copiedKey, setCopiedKey] = useState(false);
    const [showNewOrg, setShowNewOrg] = useState(false);

    const handleOpenClaude = async () => {
        await copyText(mcpUrl, setCopiedClaude);
        window.open('https://claude.ai/settings/connectors', '_blank', 'noopener,noreferrer');
    };

    const handleOpenChatGpt = async () => {
        await copyText(mcpUrl, setCopiedChatGpt);
        window.open('https://chatgpt.com/#settings/Connectors', '_blank', 'noopener,noreferrer');
    };

    const copyText = async (value: string, setter: (v: boolean) => void) => {
        try {
            await navigator.clipboard.writeText(value);
            setter(true);
            setTimeout(() => setter(false), 1800);
        } catch {
            // Clipboard unavailable
        }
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

            <section className="mx-auto max-w-[1280px] px-6 py-12 md:px-10 md:py-16">
                {/* Header + Organization Switcher */}
                <div className="flex flex-col justify-between gap-6 border-b border-[#E5E3DF] pb-8 md:flex-row md:items-end">
                    <div>
                        <p className="font-mono text-[11px] uppercase tracking-[0.14em] text-[#7A766E]">
                            Espacio de trabajo · Multitenant
                        </p>
                        <h1 className="mt-2 font-serif text-[38px] leading-[1.06] tracking-[-0.025em] text-[#0F0E0D]">
                            {activeOrganization?.name ?? 'Tu estudio'}
                        </h1>
                        <p className="mt-2 text-sm text-[#5C5952]">
                            Conecta Claude o ChatGPT con un clic, o emite llaves por organización
                            para tu equipo.
                        </p>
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
                                            Nombre de la organización o estudio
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

                {/* Main Grid */}
                <div className="mt-8 grid gap-6 lg:grid-cols-12">
                    {/* Left Column: Claude/ChatGPT + API Keys */}
                    <div className="space-y-6 lg:col-span-8">
                        {/* Connect to Claude & ChatGPT Card */}
                        <div className="rounded border border-[#E5E3DF] bg-white p-6">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <div>
                                    <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                                        Conector remoto · MCP OAuth 2.1
                                    </p>
                                    <h2 className="mt-1 font-serif text-2xl text-[#0F0E0D]">
                                        Claude y ChatGPT en 30 segundos
                                    </h2>
                                </div>
                                <span className="rounded bg-[#F2F1F0] px-2.5 py-1 font-mono text-[10px] text-[#4A4741]">
                                    {workosConfigured
                                        ? 'WorkOS OAuth 2.1 activo'
                                        : mcpAuthRequired
                                          ? 'Auth estricto'
                                          : 'Modo abierto + API Keys'}
                                </span>
                            </div>

                            <div className="mt-5 flex flex-wrap items-center gap-2.5">
                                <button
                                    type="button"
                                    onClick={handleOpenClaude}
                                    className="inline-flex items-center gap-2 rounded bg-[#0F0E0D] px-4 py-2.5 text-xs font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825]"
                                >
                                    <span>
                                        {copiedClaude
                                            ? 'URL copiada · pega en Add custom connector'
                                            : 'Conectar en Claude'}
                                    </span>
                                    <ArrowUpRight className="h-3.5 w-3.5" strokeWidth={1.6} />
                                </button>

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
                                Al hacer clic copiamos la URL y abrimos Conectores: elige{' '}
                                <span className="font-medium text-[#0F0E0D]">
                                    Add custom connector
                                </span>{' '}
                                (Claude) o{' '}
                                <span className="font-medium text-[#0F0E0D]">Nuevo servidor</span>{' '}
                                (ChatGPT), pega la URL y autoriza con Google.
                            </p>
                        </div>

                        {/* API Keys Card */}
                        <div className="rounded border border-[#E5E3DF] bg-white p-6">
                            <div className="flex items-center gap-2">
                                <KeyRound className="h-4 w-4 text-[#5C5952]" strokeWidth={1.6} />
                                <h2 className="font-serif text-2xl text-[#0F0E0D]">
                                    API Keys del estudio
                                </h2>
                            </div>
                            <p className="mt-1 text-xs text-[#5C5952]">
                                Para integraciones privadas o scripts internos de{' '}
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
                                            {processing ? 'Generando...' : 'Generar API Key'}
                                        </button>
                                    </>
                                )}
                            </Form>

                            <div className="mt-5 overflow-x-auto">
                                {apiKeys.length === 0 ? (
                                    <p className="rounded bg-[#FAFAF9] px-4 py-6 text-center text-xs text-[#7A766E]">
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
                                                        {key.last_used_at ?? 'Sin uso aún'}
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

                    {/* Right Column: Members + Recent Usage */}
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

                        {/* Recent MCP Activity */}
                        <div className="rounded border border-[#E5E3DF] bg-white p-6">
                            <div className="flex items-center justify-between">
                                <h2 className="font-serif text-xl text-[#0F0E0D]">
                                    Consultas MCP recientes
                                </h2>
                                <span className="font-mono text-[10px] uppercase tracking-[0.1em] text-[#7A766E]">
                                    Últimas 15
                                </span>
                            </div>

                            {recentUsage.length === 0 ? (
                                <p className="mt-4 rounded bg-[#FAFAF9] px-3 py-5 text-center text-xs text-[#7A766E]">
                                    Las consultas autenticadas de esta organización aparecerán aquí.
                                </p>
                            ) : (
                                <ul className="mt-4 divide-y divide-[#EFECE6]">
                                    {recentUsage.map((log) => (
                                        <li
                                            key={log.id}
                                            className="flex items-center justify-between py-2.5 text-xs"
                                        >
                                            <div className="min-w-0">
                                                <p className="truncate font-mono text-[11px] text-[#0F0E0D]">
                                                    {log.tool_name ?? log.method}
                                                </p>
                                                <p className="text-[10px] text-[#7A766E]">
                                                    {log.auth_kind}
                                                </p>
                                            </div>
                                            <div className="ml-2 shrink-0 text-right font-mono text-[11px]">
                                                <span
                                                    className={
                                                        log.ok
                                                            ? 'text-[#1F4E3D]'
                                                            : 'text-[#991B1B]'
                                                    }
                                                >
                                                    {log.latency_ms} ms
                                                </span>
                                            </div>
                                        </li>
                                    ))}
                                </ul>
                            )}
                        </div>
                    </div>
                </div>
            </section>
        </SiteLayout>
    );
}
