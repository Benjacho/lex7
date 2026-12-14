import { Head, Link, usePage } from '@inertiajs/react';
import { ArrowRight, ShieldCheck } from 'lucide-react';
import { McpConnectTabs } from '../components/McpConnectTabs';
import { SiteLayout } from '../layouts/SiteLayout';
import type { AuthUser, NormSummary, SnapshotMeta } from '../types/lex7';

interface McpPageProps {
    meta: SnapshotMeta;
    sampleNorms: NormSummary[];
    mcpUrl: string;
}

export default function Mcp({ meta, sampleNorms, mcpUrl }: McpPageProps) {
    const page = usePage<{ authUser?: AuthUser | null }>();
    const authUser = page.props.authUser ?? null;

    const tools = [
        {
            name: 'Identificación de normas',
            desc: 'Reconoce nombres usuales ("LPAG", "TUO del IGV", "Ley 32069") y señala si fueron reemplazados.',
        },
        {
            name: 'Vigencia y texto oficial',
            desc: 'Devuelve el texto literal del SPIJ, si el artículo está vigente o derogado y alertas normativas.',
        },
        {
            name: `Búsqueda en ${meta.articles_count.toLocaleString('es-PE')} artículos`,
            desc: 'Encuentra artículos relevantes por concepto o palabra clave en milisegundos.',
        },
        {
            name: 'Auditoría de citas en escritos',
            desc: 'Detecta artículos derogados, inexistentes y entidades reemplazadas (OSCE → OECE, CNM → JNJ).',
        },
        {
            name: 'Congreso 2026–2031',
            desc: 'Consulta proyectos de ley vigentes en trámite y sus conflictos constitucionales.',
        },
    ];

    return (
        <SiteLayout meta={meta}>
            <Head title="Conectar a tu IA — lex7" />

            <section className="border-b border-[#E5E3DF] bg-[#FAFAF9] py-14">
                <div className="mx-auto max-w-[1280px] px-6 md:px-10">
                    <h1 className="font-serif text-4xl font-normal tracking-[-0.02em] text-[#0F0E0D] md:text-6xl">
                        Conecta lex7 a tu IA
                    </h1>
                    <p className="mt-2 max-w-2xl text-sm text-[#5C5952]">
                        Haz que Claude o ChatGPT consulten el texto oficial del SPIJ antes de
                        responder.
                    </p>
                </div>
            </section>

            <section className="py-12">
                <div className="mx-auto max-w-[1280px] space-y-14 px-6 md:px-10">
                    {/* Connect & Capabilities */}
                    <div className="grid gap-8 lg:grid-cols-12">
                        <div className="lg:col-span-7">
                            {authUser ? (
                                <>
                                    <div className="mb-4 flex flex-wrap items-baseline justify-between gap-2">
                                        <h2 className="font-serif text-2xl font-normal text-[#0F0E0D]">
                                            Conectar en Claude y ChatGPT
                                        </h2>
                                        <Link
                                            href="/dashboard"
                                            className="inline-flex items-center gap-1 text-xs text-[#5C5952] underline underline-offset-2 transition-colors hover:text-[#0F0E0D]"
                                        >
                                            <span>Ir a tu panel</span>
                                            <ArrowRight className="h-3.5 w-3.5" strokeWidth={1.5} />
                                        </Link>
                                    </div>
                                    <McpConnectTabs mcpUrl={mcpUrl} />
                                </>
                            ) : (
                                <div className="flex h-full flex-col justify-between rounded border border-[#E5E3DF] bg-white p-6 md:p-8">
                                    <div>
                                        <p className="font-mono text-[10px] uppercase tracking-[0.14em] text-[#7A766E]">
                                            Conectar en Claude y ChatGPT · 30 segundos
                                        </p>
                                        <h2 className="mt-2 font-serif text-3xl font-normal leading-tight text-[#0F0E0D]">
                                            Inicia sesión para conectar tu IA
                                        </h2>
                                        <p className="mt-3 max-w-xl text-sm leading-relaxed text-[#5C5952]">
                                            Entra con Google o tu correo corporativo para activar
                                            tu espacio, conectar Claude o ChatGPT en un clic y ver
                                            el historial de verificaciones de tu estudio.
                                        </p>

                                        <div className="mt-6 grid gap-3 sm:grid-cols-3">
                                            <div className="rounded border border-[#E5E3DF] bg-[#FAFAF9] p-3.5">
                                                <span className="font-mono text-[10px] text-[#7A766E]">
                                                    01
                                                </span>
                                                <div className="mt-1 text-xs font-medium text-[#0F0E0D]">
                                                    Inicia sesión
                                                </div>
                                                <p className="mt-1 text-[11px] leading-relaxed text-[#5C5952]">
                                                    Crea tu cuenta gratis con Google o correo
                                                    corporativo.
                                                </p>
                                            </div>
                                            <div className="rounded border border-[#E5E3DF] bg-[#FAFAF9] p-3.5">
                                                <span className="font-mono text-[10px] text-[#7A766E]">
                                                    02
                                                </span>
                                                <div className="mt-1 text-xs font-medium text-[#0F0E0D]">
                                                    Conecta en 1 clic
                                                </div>
                                                <p className="mt-1 text-[11px] leading-relaxed text-[#5C5952]">
                                                    Autoriza lex7 directo en Claude o ChatGPT desde
                                                    tu panel.
                                                </p>
                                            </div>
                                            <div className="rounded border border-[#E5E3DF] bg-[#FAFAF9] p-3.5">
                                                <span className="font-mono text-[10px] text-[#7A766E]">
                                                    03
                                                </span>
                                                <div className="mt-1 text-xs font-medium text-[#0F0E0D]">
                                                    Consulta con respaldo
                                                </div>
                                                <p className="mt-1 text-[11px] leading-relaxed text-[#5C5952]">
                                                    Verifica vigencia, artículos y proyectos del
                                                    Congreso al instante.
                                                </p>
                                            </div>
                                        </div>
                                    </div>

                                    <div className="mt-7 flex flex-wrap items-center justify-between gap-4 border-t border-[#EFECE6] pt-6">
                                        <Link
                                            href="/login"
                                            className="inline-flex items-center gap-2 rounded bg-[#0F0E0D] px-5 py-3 text-sm font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825]"
                                        >
                                            <span>Iniciar sesión para conectar</span>
                                            <ArrowRight className="h-4 w-4" strokeWidth={1.6} />
                                        </Link>
                                        <span className="inline-flex items-center gap-1.5 text-xs text-[#7A766E]">
                                            <ShieldCheck className="h-3.5 w-3.5" strokeWidth={1.6} />
                                            Claude (web y desktop) · ChatGPT
                                        </span>
                                    </div>
                                </div>
                            )}
                        </div>

                        <div className="rounded border border-[#E5E3DF] bg-white p-6 lg:col-span-5">
                            <h3 className="font-serif text-2xl font-normal text-[#0F0E0D]">
                                Capacidades disponibles
                            </h3>
                            <div className="mt-4 divide-y divide-[#E5E3DF]">
                                {tools.map((t) => (
                                    <div key={t.name} className="py-3 first:pt-0 last:pb-0">
                                        <div className="text-xs font-medium text-[#0F0E0D]">
                                            {t.name}
                                        </div>
                                        <p className="mt-1 text-xs text-[#5C5952]">{t.desc}</p>
                                    </div>
                                ))}
                            </div>
                        </div>
                    </div>

                    {/* Sample Indexed Norms */}
                    <div>
                        <h2 className="font-serif text-2xl font-normal text-[#0F0E0D]">
                            Normas principales indexadas ({meta.laws_count})
                        </h2>
                        <div className="mt-4 grid gap-px border border-[#E5E3DF] bg-[#E5E3DF] sm:grid-cols-2 lg:grid-cols-3">
                            {sampleNorms.map((n) => (
                                <div key={n.id} className="bg-white p-4">
                                    <div className="flex items-center justify-between font-mono text-[11px] text-[#7A766D]">
                                        <span>{n.id}</span>
                                        <span>{n.max_num} arts.</span>
                                    </div>
                                    <div className="mt-1 line-clamp-1 text-xs font-medium text-[#0F0E0D]">
                                        {n.title}
                                    </div>
                                </div>
                            ))}
                        </div>
                    </div>
                </div>
            </section>
        </SiteLayout>
    );
}
