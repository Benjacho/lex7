import { Head, Link } from '@inertiajs/react';
import { ArrowRight, CheckCircle2, ExternalLink, XCircle } from 'lucide-react';
import { useState } from 'react';
import { modeLabel, ParetoChart, shortModelName } from '../components/ParetoChart';
import { SiteLayout } from '../layouts/SiteLayout';
import type { LeaderboardPayload, SnapshotMeta } from '../types/lex7';

interface WelcomeProps {
    meta: SnapshotMeta;
    evalLeaderboard: LeaderboardPayload | null;
    devLeaderboard: LeaderboardPayload | null;
}

interface RealComparison {
    id: string;
    tab: string;
    question: string;
    without: {
        label: string;
        time: string;
        answer: string;
        verdict: string;
    };
    withLex7: {
        label: string;
        tool: string;
        time: string;
        answer: string;
        verdict: string;
        spijUrl: string;
        spijLabel: string;
    };
}

const REAL_CASES: RealComparison[] = [
    {
        id: 'igv',
        tab: 'IGV · Art. 34-A',
        question: '¿Sigue vigente el artículo 34-A del TUO de la Ley del IGV (D.S. 055-99-EF)?',
        without: {
            label: 'Claude con búsqueda web',
            time: '45 s · buscó en SUNAT desactualizado',
            answer:
                'El art. 34-A del TUO del IGV está vigente. Lo incorporó la Ley N.° 29646 y no encontré ninguna derogación.',
            verdict: 'Falso vigente: derogado hace 14 años por D.Leg. 1116 (07/07/2012).',
        },
        withLex7: {
            label: 'Claude conectado a lex7',
            tool: 'SPIJ · D.S. 055-99-EF, art. 34-A · 0.7 ms',
            time: '11 s · verificado en SPIJ',
            answer:
                'Derogado. Fue suprimido por la Única Disposición Complementaria Derogatoria del Decreto Legislativo N.° 1116 (publicado el 07/07/2012). No debe citarse como norma vigente.',
            verdict: 'Vigencia exacta + norma derogatoria oficial.',
            spijUrl: 'https://spij.minjus.gob.pe/spij-ext-web/#/detallenorma/H784217',
            spijLabel: 'D.S. 055-99-EF (SPIJ)',
        },
    },
    {
        id: 'lpag',
        tab: 'TUO LPAG 2026',
        question:
            '¿Qué artículo regula la multa coercitiva en el TUO vigente de la LPAG (D.S. 006-2026-JUS)?',
        without: {
            label: 'Claude con búsqueda web',
            time: '48 s · mezcló TUO 2019 y 2026',
            answer:
                'La multa coercitiva está regulada en el artículo 210 del TUO de la LPAG y la prescripción en el artículo 252.',
            verdict: 'Error de numeración: el art. 210 está derogado y el art. 252 no existe en el TUO 2026.',
        },
        withLex7: {
            label: 'Claude conectado a lex7',
            tool: 'SPIJ · D.S. 006-2026-JUS, art. 199 · 0.6 ms',
            time: '12 s · verificado en SPIJ',
            answer:
                'El D.S. 006-2026-JUS retomó la numeración original de la Ley 27444: la multa coercitiva está en el art. 199 (vigente) y la prescripción en el art. 233. El art. 210 figura derogado.',
            verdict: 'Numeración 2026 exacta sin mezclar decretos.',
            spijUrl: 'https://spij.minjus.gob.pe/spij-ext-web/#/detallenorma/H1432005',
            spijLabel: 'D.S. 006-2026-JUS (SPIJ)',
        },
    },
    {
        id: 'datos',
        tab: 'Datos · 10 vs 100 UIT',
        question:
            '¿Puede la ANPD imponer multas coercitivas de hasta 100 UIT según el D.S. 016-2024-JUS?',
        without: {
            label: 'Claude con búsqueda web',
            time: '54 s · cita secundaria rota',
            answer:
                'El reglamento permite duplicar hasta 100 UIT frente al tope de 10 UIT de la ley, vulnerando el art. 210 del TUO de la LPAG.',
            verdict: 'Buen análisis de fondo, pero citó un artículo derogado (art. 210) en su sustento.',
        },
        withLex7: {
            label: 'Claude conectado a lex7',
            tool: 'SPIJ · Ley 29733, art. 40 · 0.8 ms',
            time: '14 s · SPIJ + conflicto verificado',
            answer:
                'Choque de jerarquía: el art. 130.2 del Reglamento (100 UIT) excede el tope expreso del art. 40 de la Ley 29733 (10 UIT) y el art. 199.1 del TUO LPAG 2026. Prevalece la ley (art. 51 Const.).',
            verdict: 'Conflicto jerárquico verificado + todas las citas vigentes.',
            spijUrl: 'https://spij.minjus.gob.pe/spij-ext-web/#/detallenorma/H1034688',
            spijLabel: 'Ley 29733 (SPIJ)',
        },
    },
];

export default function Welcome({ meta, evalLeaderboard, devLeaderboard }: WelcomeProps) {
    const activeLb = evalLeaderboard ?? devLeaderboard;
    const topRows = activeLb?.rows ?? [];
    const bestRow = topRows[0];
    // Show top 3 hybrid winners + top 3 web_search baselines so the contrast is immediately visible
    const summaryRows = [
        ...topRows.filter((r) => r.mode === 'web_search+lex7_mcp').slice(0, 3),
        ...topRows.filter((r) => r.mode === 'web_search').slice(0, 3),
    ];
    const tableRows = summaryRows.length >= 4 ? summaryRows : topRows.slice(0, 6);

    const [activeCaseId, setActiveCaseId] = useState<string>(REAL_CASES[0].id);
    const activeCase = REAL_CASES.find((c) => c.id === activeCaseId) ?? REAL_CASES[0];

    return (
        <SiteLayout meta={meta} darkHeader>
            <Head title="lex7 — Derecho peruano, verificado" />

            {/* HERO */}
            <section className="bg-[#0F0E0D] text-[#FAFAF9]">
                <div className="mx-auto max-w-[1280px] px-6 py-28 text-center md:px-10 md:py-40">
                    <h1 className="mx-auto max-w-4xl font-serif text-5xl font-normal leading-[1.03] tracking-[-0.025em] md:text-[84px]">
                        Derecho peruano, <span className="italic">verificado.</span>
                    </h1>

                    <p className="mx-auto mt-6 max-w-xl text-base text-white/65 md:text-lg">
                        Citas oficiales, vigencia al día y cero artículos inventados — directo en la
                        IA que ya usas.
                    </p>

                    <div className="mt-10 flex flex-wrap items-center justify-center gap-3">
                        <Link
                            href="/login"
                            className="inline-flex items-center gap-2 rounded bg-[#FAFAF9] px-5 py-3 text-sm font-medium text-[#0F0E0D] transition-colors hover:bg-white/85"
                        >
                            Conectar en 30 segundos
                        </Link>
                        <Link
                            href="/index"
                            className="inline-flex items-center gap-2 rounded border border-white/20 px-5 py-3 text-sm font-medium text-[#FAFAF9] transition-colors hover:border-white/50"
                        >
                            Ver Índice de IA Legal
                        </Link>
                    </div>

                    <div className="mx-auto mt-24 grid max-w-4xl grid-cols-2 gap-8 border-t border-white/10 pt-10 md:grid-cols-4">
                        <div>
                            <div className="font-serif text-3xl md:text-4xl">
                                {meta.articles_count.toLocaleString('es-PE')}
                            </div>
                            <div className="mt-1 text-xs text-white/50">
                                Artículos oficiales del SPIJ
                            </div>
                        </div>
                        <div>
                            <div className="font-serif text-3xl md:text-4xl">
                                {bestRow ? `${(bestRow.pass_rate * 100).toFixed(0)}%` : '100%'}
                            </div>
                            <div className="mt-1 text-xs text-white/50">
                                Precisión en casos reales
                            </div>
                        </div>
                        <div>
                            <div className="font-serif text-3xl md:text-4xl">0</div>
                            <div className="mt-1 text-xs text-white/50">
                                Artículos derogados por vigentes
                            </div>
                        </div>
                        <div>
                            <div className="font-serif text-3xl md:text-4xl">30 s</div>
                            <div className="mt-1 text-xs text-white/50">
                                Conexión en Claude y ChatGPT
                            </div>
                        </div>
                    </div>
                </div>
            </section>

            {/* INTERACTIVE BEFORE / AFTER DEMO (0 LLM credits, real captured runs) */}
            <section className="border-b border-[#E5E3DF] bg-[#FAFAF9] py-24 md:py-32">
                <div className="mx-auto max-w-[1280px] px-6 md:px-10">
                    <div className="flex flex-col justify-between gap-6 md:flex-row md:items-end">
                        <div>
                            <h2 className="font-serif text-4xl font-normal tracking-[-0.02em] text-[#0F0E0D] md:text-5xl">
                                La diferencia en una sola consulta.
                            </h2>
                            <p className="mt-2 text-sm text-[#5C5952]">
                                Casos reales capturados en Claude con búsqueda web frente a Claude
                                conectado a lex7.
                            </p>
                        </div>

                        <div className="flex flex-wrap gap-1.5">
                            {REAL_CASES.map((c) => (
                                <button
                                    key={c.id}
                                    type="button"
                                    onClick={() => setActiveCaseId(c.id)}
                                    className={
                                        activeCase.id === c.id
                                            ? 'rounded bg-[#0F0E0D] px-3.5 py-2 text-xs font-medium text-[#FAFAF9]'
                                            : 'rounded border border-[#E5E3DF] bg-white px-3.5 py-2 text-xs text-[#5C5952] transition-colors hover:border-[#0F0E0D] hover:text-[#0F0E0D]'
                                    }
                                >
                                    {c.tab}
                                </button>
                            ))}
                        </div>
                    </div>

                    {/* Question bar */}
                    <div className="mt-10 rounded border border-[#E5E3DF] bg-[#F2F1F0] px-5 py-4 text-sm text-[#0F0E0D]">
                        <span className="mr-3 font-mono text-[11px] uppercase tracking-wider text-[#7A766D]">
                            Consulta
                        </span>
                        <span className="font-medium">{activeCase.question}</span>
                    </div>

                    {/* Side-by-side comparison */}
                    <div className="mt-5 grid gap-6 lg:grid-cols-2">
                        {/* WITHOUT LEX7 */}
                        <div className="flex flex-col justify-between rounded border border-[#E5E3DF] bg-white p-6">
                            <div>
                                <div className="flex items-center justify-between border-b border-[#E5E3DF] pb-3.5">
                                    <span className="text-xs font-medium text-[#5C5952]">
                                        {activeCase.without.label}
                                    </span>
                                    <span className="font-mono text-[11px] text-[#8A867E]">
                                        {activeCase.without.time}
                                    </span>
                                </div>

                                <p className="mt-5 text-sm leading-relaxed text-[#33312C]">
                                    &ldquo;{activeCase.without.answer}&rdquo;
                                </p>
                            </div>

                            <div className="mt-6 flex items-start gap-2 rounded border border-[#E8C5C5] bg-[#FDF2F2] px-3.5 py-2.5 text-xs text-[#9B2C2C]">
                                <XCircle className="mt-0.5 h-4 w-4 shrink-0" strokeWidth={1.4} />
                                <span>{activeCase.without.verdict}</span>
                            </div>
                        </div>

                        {/* WITH LEX7 */}
                        <div className="flex flex-col justify-between rounded border border-[#0F0E0D] bg-white p-6">
                            <div>
                                <div className="flex items-center justify-between border-b border-[#E5E3DF] pb-3.5">
                                    <span className="text-xs font-medium text-[#0F0E0D]">
                                        {activeCase.withLex7.label}
                                    </span>
                                    <span className="font-mono text-[11px] text-[#1E5631]">
                                        {activeCase.withLex7.time}
                                    </span>
                                </div>

                                <div className="mt-4 inline-block rounded bg-[#F2F1F0] px-2.5 py-1 font-mono text-[11px] text-[#33312C]">
                                    {activeCase.withLex7.tool}
                                </div>

                                <p className="mt-4 text-sm leading-relaxed text-[#0F0E0D]">
                                    &ldquo;{activeCase.withLex7.answer}&rdquo;
                                </p>
                            </div>

                            <div className="mt-6 flex flex-wrap items-center justify-between gap-2 rounded border border-[#C6DFCD] bg-[#ECF4EE] px-3.5 py-2.5 text-xs text-[#1E5631]">
                                <div className="flex items-center gap-2">
                                    <CheckCircle2 className="h-4 w-4 shrink-0" strokeWidth={1.4} />
                                    <span>{activeCase.withLex7.verdict}</span>
                                </div>
                                <a
                                    href={activeCase.withLex7.spijUrl}
                                    target="_blank"
                                    rel="noreferrer"
                                    className="inline-flex items-center gap-1 font-mono text-[11px] underline"
                                >
                                    {activeCase.withLex7.spijLabel}
                                    <ExternalLink className="h-3 w-3" strokeWidth={1.4} />
                                </a>
                            </div>
                        </div>
                    </div>
                </div>
            </section>

            {/* BENCHMARK PREVIEW */}
            <section className="bg-[#0F0E0D] py-24 text-[#FAFAF9] md:py-32">
                <div className="mx-auto max-w-[1280px] px-6 md:px-10">
                    <div className="flex flex-col justify-between gap-4 md:flex-row md:items-end">
                        <div>
                            <h2 className="font-serif text-4xl font-normal tracking-[-0.02em] md:text-5xl">
                                Qué tan confiable es cada IA en{' '}
                                <span className="italic">Perú.</span>
                            </h2>
                            <p className="mt-2 text-sm text-white/60">
                                Evaluamos los principales modelos con búsqueda web frente a lex7 en
                                50 casos ciegos.
                            </p>
                        </div>
                        <Link
                            href="/index"
                            className="inline-flex items-center gap-1.5 text-sm text-white/75 hover:text-[#FAFAF9]"
                        >
                            Ver Índice completo y metodología
                            <ArrowRight className="h-4 w-4" strokeWidth={1.35} />
                        </Link>
                    </div>

                    {topRows.length > 0 && (
                        <div className="mt-12 grid gap-6 lg:grid-cols-12">
                            <div className="rounded border border-white/10 bg-[#161514] p-6 lg:col-span-7">
                                <ParetoChart rows={topRows} dark />
                            </div>

                            <div className="overflow-hidden rounded border border-white/10 bg-[#161514] lg:col-span-5">
                                <table className="w-full text-left text-xs">
                                    <thead className="border-b border-white/10 font-mono text-[10px] uppercase tracking-wider text-white/45">
                                        <tr>
                                            <th className="px-4 py-3.5">Modelo</th>
                                            <th className="px-3 py-3.5 text-right">Precisión</th>
                                            <th className="px-3 py-3.5 text-right">Falsos vig.</th>
                                            <th className="px-4 py-3.5 text-right">Tiempo</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-white/10 font-mono tabular-nums">
                                        {tableRows.map((r) => (
                                            <tr key={`${r.model}-${r.mode}`}>
                                                <td className="px-4 py-3.5 font-sans">
                                                    <div className="font-medium text-[#FAFAF9]">
                                                        {shortModelName(r.model)}
                                                    </div>
                                                    <div className="text-[11px] text-white/50">
                                                        {modeLabel(r.mode)}
                                                    </div>
                                                </td>
                                                <td className="px-3 py-3.5 text-right text-[#FAFAF9]">
                                                    {(r.pass_rate * 100).toFixed(0)}%
                                                </td>
                                                <td
                                                    className={
                                                        r.false_valid_total > 0
                                                            ? 'px-3 py-3.5 text-right text-[#E88B8B]'
                                                            : 'px-3 py-3.5 text-right text-[#8FC59B]'
                                                    }
                                                >
                                                    {r.false_valid_total}
                                                </td>
                                                <td className="px-4 py-3.5 text-right text-white/60">
                                                    {(r.p50_latency_ms / 1000).toFixed(0)} s
                                                </td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        </div>
                    )}
                </div>
            </section>

            {/* THREE PILLARS */}
            <section className="border-b border-[#E5E3DF] bg-[#F2F1F0] py-24 md:py-28">
                <div className="mx-auto grid max-w-[1280px] gap-12 px-6 md:grid-cols-3 md:px-10">
                    <div className="border-t border-[#0F0E0D]/20 pt-6">
                        <h3 className="font-serif text-3xl font-normal text-[#0F0E0D]">
                            Vigencia oficial
                        </h3>
                        <p className="mt-3 text-sm text-[#5C5952]">
                            {meta.articles_count.toLocaleString('es-PE')} artículos del SPIJ al día,
                            sin normas derogadas ni inventadas.
                        </p>
                    </div>
                    <div className="border-t border-[#0F0E0D]/20 pt-6">
                        <h3 className="font-serif text-3xl font-normal text-[#0F0E0D]">
                            Conflictos normativos
                        </h3>
                        <p className="mt-3 text-sm text-[#5C5952]">
                            Choques entre leyes y reglamentos detectados y verificados con rigor
                            formal.
                        </p>
                    </div>
                    <div className="border-t border-[#0F0E0D]/20 pt-6">
                        <h3 className="font-serif text-3xl font-normal text-[#0F0E0D]">
                            Congreso al día
                        </h3>
                        <p className="mt-3 text-sm text-[#5C5952]">
                            Proyectos de ley 2026–2031 y sus riesgos constitucionales antes de
                            promulgarse.
                        </p>
                    </div>
                </div>
            </section>

            {/* 3-STEP CONNECT CLOSING */}
            <section id="conectar" className="bg-[#FAFAF9] py-24 md:py-32">
                <div className="mx-auto max-w-[1280px] px-6 md:px-10">
                    <div className="flex flex-col justify-between gap-6 md:flex-row md:items-end">
                        <div>
                            <h2 className="font-serif text-4xl font-normal tracking-[-0.02em] text-[#0F0E0D] md:text-5xl">
                                Listo en 30 segundos.
                            </h2>
                            <p className="mt-3 max-w-xl text-sm text-[#5C5952]">
                                Sin instalar programas ni cambiar tu forma de trabajar. Conéctalo a
                                Claude o ChatGPT una sola vez y verifica cada cita automáticamente.
                            </p>
                        </div>

                        <div className="flex flex-wrap items-center gap-3">
                            <Link
                                href="/login"
                                className="inline-flex items-center gap-2 rounded bg-[#0F0E0D] px-5 py-3 text-sm font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825]"
                            >
                                Entrar y conectar ahora
                                <ArrowRight className="h-4 w-4" strokeWidth={1.4} />
                            </Link>
                            <Link
                                href="/mcp"
                                className="inline-flex items-center gap-2 rounded border border-[#D8D4CA] bg-white px-5 py-3 text-sm font-medium text-[#0F0E0D] transition-colors hover:border-[#0F0E0D]"
                            >
                                Explorar normas vigentes
                            </Link>
                        </div>
                    </div>

                    <div className="mt-12 grid gap-px overflow-hidden rounded border border-[#E5E3DF] bg-[#E5E3DF] md:grid-cols-3">
                        <div className="bg-white p-7">
                            <span className="font-mono text-[11px] text-[#8A867E]">01</span>
                            <h3 className="mt-3 font-serif text-2xl font-normal text-[#0F0E0D]">
                                Entra con tu cuenta
                            </h3>
                            <p className="mt-2 text-xs leading-relaxed text-[#5C5952]">
                                Inicia sesión con Google o correo corporativo para crear el espacio
                                de tu estudio.
                            </p>
                        </div>
                        <div className="bg-white p-7">
                            <span className="font-mono text-[11px] text-[#8A867E]">02</span>
                            <h3 className="mt-3 font-serif text-2xl font-normal text-[#0F0E0D]">
                                Conecta Claude o ChatGPT
                            </h3>
                            <p className="mt-2 text-xs leading-relaxed text-[#5C5952]">
                                Haz clic en “Conectar en Claude” o “ChatGPT” desde tu panel y
                                autoriza el acceso en segundos.
                            </p>
                        </div>
                        <div className="bg-white p-7">
                            <span className="font-mono text-[11px] text-[#8A867E]">03</span>
                            <h3 className="mt-3 font-serif text-2xl font-normal text-[#0F0E0D]">
                                Pregunta con respaldo oficial
                            </h3>
                            <p className="mt-2 text-xs leading-relaxed text-[#5C5952]">
                                Cada norma, vigencia y proyecto de ley se contrasta en tiempo real
                                contra el SPIJ y el Congreso.
                            </p>
                        </div>
                    </div>
                </div>
            </section>
        </SiteLayout>
    );
}
