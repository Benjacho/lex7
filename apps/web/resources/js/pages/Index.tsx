import { Head } from '@inertiajs/react';
import { Award, ExternalLink, ShieldCheck, Wallet, Zap } from 'lucide-react';
import { useMemo, useState } from 'react';
import {
    IntelligenceChart,
    MODE_DESCRIPTIONS,
    modeLabel,
    ModeShapeIcon,
    shortModelName,
} from '../components/ParetoChart';
import { SiteLayout } from '../layouts/SiteLayout';
import type { IndexRow, LeaderboardPayload, ShaSum, SnapshotMeta } from '../types/lex7';

interface IndexPageProps {
    meta: SnapshotMeta;
    evalLeaderboard: LeaderboardPayload | null;
    devLeaderboard: LeaderboardPayload | null;
    sha256Sums: ShaSum[];
}

function MetricCell({
    value,
    highlight = false,
}: {
    value: number | null | undefined;
    highlight?: boolean;
}) {
    if (value === null || value === undefined) {
        return <span className="text-[#A8A39B]">—</span>;
    }
    const pct = Math.round(value * 100);
    return (
        <div className="flex flex-col items-end gap-1">
            <span className={highlight ? 'font-medium text-[#0F0E0D]' : 'text-[#33312C]'}>
                {pct}%
            </span>
            <div className="h-[3px] w-14 overflow-hidden rounded-full bg-[#EAE7E1]">
                <div
                    className={
                        pct >= 95
                            ? 'h-full bg-[#1E5631]'
                            : pct >= 70
                              ? 'h-full bg-[#0F0E0D]'
                              : 'h-full bg-[#B47B2B]'
                    }
                    style={{ width: `${pct}%` }}
                />
            </div>
        </div>
    );
}

function MatrixCell({ row, emphasize = false }: { row?: IndexRow; emphasize?: boolean }) {
    if (!row) return <span className="text-[#A8A39B]">—</span>;
    const pct = Math.round(row.pass_rate * 100);
    return (
        <div className="flex flex-col items-end gap-1">
            <span
                className={
                    emphasize
                        ? 'text-sm font-semibold text-[#1E5631]'
                        : 'text-sm font-medium text-[#0F0E0D]'
                }
            >
                {pct}%
            </span>
            <div className="h-[3px] w-16 overflow-hidden rounded-full bg-[#EAE7E1]">
                <div
                    className={
                        emphasize
                            ? 'h-full bg-[#1E5631]'
                            : pct >= 75
                              ? 'h-full bg-[#0F0E0D]'
                              : 'h-full bg-[#B47B2B]'
                    }
                    style={{ width: `${pct}%` }}
                />
            </div>
            <span className="font-mono text-[10px] text-[#7A766D]">
                {(row.p50_latency_ms / 1000).toFixed(0)}s · ${row.cost_per_100_usd.toFixed(2)}
            </span>
        </div>
    );
}

export default function Index({
    meta,
    evalLeaderboard,
    devLeaderboard,
    sha256Sums,
}: IndexPageProps) {
    const [modeFilter, setModeFilter] = useState<string>('all');
    const [tableView, setTableView] = useState<'matrix' | 'detail'>('matrix');

    const active = evalLeaderboard ?? devLeaderboard;
    const allRows: IndexRow[] = active?.rows ?? [];
    const rows =
        modeFilter === 'all' ? allRows : allRows.filter((r) => r.mode === modeFilter);

    const leaders = useMemo(() => {
        if (allRows.length === 0) return null;
        const mostAccurate = [...allRows].sort(
            (a, b) => b.pass_rate - a.pass_rate || a.cost_per_100_usd - b.cost_per_100_usd,
        )[0];
        const highAccuracy = allRows.filter((r) => r.pass_rate >= 0.95);
        const fastestTop = [...(highAccuracy.length ? highAccuracy : allRows)].sort(
            (a, b) => a.p50_latency_ms - b.p50_latency_ms,
        )[0];
        const bestValue = [...(highAccuracy.length ? highAccuracy : allRows)].sort(
            (a, b) => a.cost_per_100_usd - b.cost_per_100_usd,
        )[0];
        return { mostAccurate, fastestTop, bestValue };
    }, [allRows]);

    const matrixRows = useMemo(() => {
        const grouped = new Map<
            string,
            {
                model: string;
                raw?: IndexRow;
                web?: IndexRow;
                lex7?: IndexRow;
                hybrid?: IndexRow;
            }
        >();
        for (const r of allRows) {
            const g = grouped.get(r.model) ?? { model: r.model };
            if (r.mode === 'raw') g.raw = r;
            if (r.mode === 'web_search') g.web = r;
            if (r.mode === 'lex7_mcp') g.lex7 = r;
            if (r.mode === 'web_search+lex7_mcp') g.hybrid = r;
            grouped.set(r.model, g);
        }
        return Array.from(grouped.values()).sort(
            (a, b) =>
                (b.hybrid?.pass_rate ?? 0) - (a.hybrid?.pass_rate ?? 0) ||
                (a.hybrid?.cost_per_100_usd ?? 999) - (b.hybrid?.cost_per_100_usd ?? 999),
        );
    }, [allRows]);

    const modeOrder: Array<'raw' | 'web_search' | 'lex7_mcp' | 'web_search+lex7_mcp'> = [
        'raw',
        'web_search',
        'lex7_mcp',
        'web_search+lex7_mcp',
    ];

    return (
        <SiteLayout meta={meta}>
            <Head title="Legal Peru AI Index — lex7" />

            <section className="border-b border-[#E5E3DF] bg-[#FAFAF9] py-14">
                <div className="mx-auto flex max-w-[1280px] flex-col justify-between gap-6 px-6 md:flex-row md:items-end md:px-10">
                    <div>
                        <h1 className="font-serif text-4xl font-normal tracking-[-0.02em] text-[#0F0E0D] md:text-6xl">
                            Legal Peru AI Index
                        </h1>
                        <p className="mt-2 max-w-2xl text-sm text-[#5C5952]">
                            Ranking independiente de precisión, velocidad y costo en 50 casos de
                            derecho peruano — corte SPIJ {meta.snapshot_date}.
                        </p>
                    </div>
                    <div className="font-mono text-[11px] text-[#7A766D]">
                        pass@1 · 1 corrida · N=50 casos ciegos · IC 95% Wilson
                    </div>
                </div>
            </section>

            <section className="py-12">
                <div className="mx-auto max-w-[1280px] space-y-10 px-6 md:px-10">
                    {/* Leading Models Strip */}
                    {leaders && (
                        <div className="grid gap-px border border-[#E5E3DF] bg-[#E5E3DF] md:grid-cols-3">
                            <div className="bg-white p-6">
                                <div className="flex items-center gap-2 text-xs text-[#5C5952]">
                                    <Award className="h-4 w-4 text-[#1E5631]" strokeWidth={1.4} />
                                    Mayor precisión
                                </div>
                                <div className="mt-3 font-serif text-2xl text-[#0F0E0D]">
                                    {shortModelName(leaders.mostAccurate.model)}
                                </div>
                                <div className="mt-1 flex items-center gap-2 text-xs text-[#5C5952]">
                                    <span>{modeLabel(leaders.mostAccurate.mode)}</span>
                                    <span>·</span>
                                    <span className="font-mono font-medium text-[#1E5631]">
                                        {(leaders.mostAccurate.pass_rate * 100).toFixed(0)}% (
                                        {leaders.mostAccurate.passed_cases}/
                                        {leaders.mostAccurate.total_cases})
                                    </span>
                                </div>
                            </div>

                            <div className="bg-white p-6">
                                <div className="flex items-center gap-2 text-xs text-[#5C5952]">
                                    <Zap className="h-4 w-4 text-[#0F0E0D]" strokeWidth={1.4} />
                                    Más rápido (≥95% precisión)
                                </div>
                                <div className="mt-3 font-serif text-2xl text-[#0F0E0D]">
                                    {shortModelName(leaders.fastestTop.model)}
                                </div>
                                <div className="mt-1 flex items-center gap-2 text-xs text-[#5C5952]">
                                    <span>{modeLabel(leaders.fastestTop.mode)}</span>
                                    <span>·</span>
                                    <span className="font-mono font-medium text-[#0F0E0D]">
                                        {(leaders.fastestTop.p50_latency_ms / 1000).toFixed(1)} s
                                        mediana
                                    </span>
                                </div>
                            </div>

                            <div className="bg-white p-6">
                                <div className="flex items-center gap-2 text-xs text-[#5C5952]">
                                    <Wallet className="h-4 w-4 text-[#0F0E0D]" strokeWidth={1.4} />
                                    Mejor costo-calidad (≥95%)
                                </div>
                                <div className="mt-3 font-serif text-2xl text-[#0F0E0D]">
                                    {shortModelName(leaders.bestValue.model)}
                                </div>
                                <div className="mt-1 flex items-center gap-2 text-xs text-[#5C5952]">
                                    <span>{modeLabel(leaders.bestValue.mode)}</span>
                                    <span>·</span>
                                    <span className="font-mono font-medium text-[#0F0E0D]">
                                        ${leaders.bestValue.cost_per_100_usd.toFixed(2)} / 100q
                                    </span>
                                </div>
                            </div>
                        </div>
                    )}

                    {/* 4-Mode Visual Guide */}
                    <div className="grid gap-px border border-[#E5E3DF] bg-[#E5E3DF] sm:grid-cols-2 lg:grid-cols-4">
                        {modeOrder.map((m) => (
                            <div key={m} className="flex items-start gap-2.5 bg-[#FAFAF9] px-4 py-3.5">
                                <div className="mt-0.5">
                                    <ModeShapeIcon mode={m} size={12} />
                                </div>
                                <div>
                                    <div className="text-xs font-medium text-[#0F0E0D]">
                                        {modeLabel(m)}
                                    </div>
                                    <div className="mt-0.5 text-[11px] text-[#6E6A62]">
                                        {MODE_DESCRIPTIONS[m]}
                                    </div>
                                </div>
                            </div>
                        ))}
                    </div>

                    {/* Main Interactive Intelligence Index Chart */}
                    {rows.length > 0 && (
                        <div className="rounded border border-[#E5E3DF] bg-white p-6 md:p-8">
                            <div className="mb-6 flex flex-col justify-between gap-4 md:flex-row md:items-end">
                                <div>
                                    <h2 className="font-serif text-3xl font-normal text-[#0F0E0D]">
                                        Frontera de eficiencia
                                    </h2>
                                    <p className="mt-1 text-xs text-[#5C5952]">
                                        Cada forma representa un modo de uso; la línea punteada
                                        muestra el salto real de cada modelo al conectar lex7.
                                    </p>
                                </div>

                                <div className="flex flex-wrap gap-1.5">
                                    {(['all', ...modeOrder] as const).map((m) => (
                                        <button
                                            key={m}
                                            type="button"
                                            onClick={() => setModeFilter(m)}
                                            className={
                                                modeFilter === m
                                                    ? 'rounded bg-[#0F0E0D] px-2.5 py-1 text-[11px] font-medium text-[#FAFAF9]'
                                                    : 'rounded border border-[#E5E3DF] bg-[#FAFAF9] px-2.5 py-1 text-[11px] text-[#5C5952] hover:border-[#0F0E0D]'
                                            }
                                        >
                                            {m === 'all' ? 'Todos' : modeLabel(m)}
                                        </button>
                                    ))}
                                </div>
                            </div>

                            <IntelligenceChart rows={rows} defaultView="cost" height={390} />
                        </div>
                    )}

                    {/* Leaderboard Section with Matrix vs Detailed Toggle */}
                    <div className="space-y-4">
                        <div className="flex flex-wrap items-center justify-between gap-3">
                            <h2 className="font-serif text-2xl font-normal text-[#0F0E0D]">
                                {tableView === 'matrix'
                                    ? 'Comparativa directa por modelo'
                                    : 'Desglose completo (12 configuraciones)'}
                            </h2>
                            <div className="inline-flex rounded border border-[#E5E3DF] bg-[#F2F1F0] p-1">
                                <button
                                    type="button"
                                    onClick={() => setTableView('matrix')}
                                    className={
                                        tableView === 'matrix'
                                            ? 'rounded bg-[#0F0E0D] px-3 py-1 text-xs font-medium text-[#FAFAF9]'
                                            : 'rounded px-3 py-1 text-xs text-[#5C5952] hover:text-[#0F0E0D]'
                                    }
                                >
                                    Por modelo
                                </button>
                                <button
                                    type="button"
                                    onClick={() => setTableView('detail')}
                                    className={
                                        tableView === 'detail'
                                            ? 'rounded bg-[#0F0E0D] px-3 py-1 text-xs font-medium text-[#FAFAF9]'
                                            : 'rounded px-3 py-1 text-xs text-[#5C5952] hover:text-[#0F0E0D]'
                                    }
                                >
                                    Detalle (12)
                                </button>
                            </div>
                        </div>

                        {tableView === 'matrix' ? (
                            <div className="overflow-x-auto rounded border border-[#E5E3DF] bg-white">
                                <table className="w-full min-w-[760px] text-left text-xs">
                                    <thead className="border-b border-[#E5E3DF] bg-[#F2F1F0] font-mono text-[10px] uppercase tracking-wider text-[#5C5952]">
                                        <tr>
                                            <th className="px-5 py-3.5">Modelo</th>
                                            <th className="px-4 py-3.5 text-right">○ Solo IA</th>
                                            <th className="px-4 py-3.5 text-right">◆ Búsqueda web</th>
                                            <th className="px-4 py-3.5 text-right">■ Solo lex7</th>
                                            <th className="px-4 py-3.5 text-right text-[#1E5631]">
                                                ● lex7 + Web
                                            </th>
                                            <th className="px-5 py-3.5 text-right">
                                                Mejora vs. Búsqueda web
                                            </th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[#E5E3DF]">
                                        {matrixRows.map((m) => {
                                            const deltaPts =
                                                m.hybrid && m.web
                                                    ? Math.round(
                                                          (m.hybrid.pass_rate - m.web.pass_rate) *
                                                              100,
                                                      )
                                                    : null;
                                            const speedX =
                                                m.hybrid && m.web && m.hybrid.p50_latency_ms > 0
                                                    ? m.web.p50_latency_ms / m.hybrid.p50_latency_ms
                                                    : null;
                                            const costX =
                                                m.hybrid && m.web && m.hybrid.cost_per_100_usd > 0
                                                    ? m.web.cost_per_100_usd /
                                                      m.hybrid.cost_per_100_usd
                                                    : null;
                                            return (
                                                <tr
                                                    key={m.model}
                                                    className="transition-colors hover:bg-[#FAFAF9]"
                                                >
                                                    <td className="px-5 py-4 font-medium text-[#0F0E0D]">
                                                        <div className="text-sm">
                                                            {shortModelName(m.model)}
                                                        </div>
                                                        <div className="mt-0.5 font-mono text-[10px] text-[#7A766D]">
                                                            {m.hybrid?.false_valid_total ?? 0} falsos
                                                            vig. con lex7 vs.{' '}
                                                            {m.web?.false_valid_total ?? 0} en Web
                                                        </div>
                                                    </td>
                                                    <td className="px-4 py-4">
                                                        <MatrixCell row={m.raw} />
                                                    </td>
                                                    <td className="px-4 py-4">
                                                        <MatrixCell row={m.web} />
                                                    </td>
                                                    <td className="px-4 py-4">
                                                        <MatrixCell row={m.lex7} />
                                                    </td>
                                                    <td className="bg-[#ECF4EE]/35 px-4 py-4">
                                                        <MatrixCell row={m.hybrid} emphasize />
                                                    </td>
                                                    <td className="px-5 py-4 text-right font-mono text-[11px]">
                                                        {deltaPts !== null && (
                                                            <div className="font-semibold text-[#1E5631]">
                                                                +{deltaPts} pts precisión
                                                            </div>
                                                        )}
                                                        <div className="mt-0.5 text-[#5C5952]">
                                                            {speedX
                                                                ? `${speedX.toFixed(1)}× más rápido`
                                                                : ''}
                                                            {speedX && costX ? ' · ' : ''}
                                                            {costX
                                                                ? `${costX.toFixed(1)}× más barato`
                                                                : ''}
                                                        </div>
                                                    </td>
                                                </tr>
                                            );
                                        })}
                                    </tbody>
                                </table>
                            </div>
                        ) : (
                            <div className="overflow-x-auto rounded border border-[#E5E3DF] bg-white">
                                <table className="w-full min-w-[900px] text-left text-xs">
                                    <thead className="border-b border-[#E5E3DF] bg-[#F2F1F0] font-mono text-[10px] uppercase tracking-wider text-[#5C5952]">
                                        <tr>
                                            <th className="px-4 py-3.5">#</th>
                                            <th className="px-3 py-3.5">Modelo</th>
                                            <th className="px-3 py-3.5">Configuración</th>
                                            <th className="px-3 py-3.5 text-right">Total</th>
                                            <th className="px-3 py-3.5 text-right">Leyes SPIJ</th>
                                            <th className="px-3 py-3.5 text-right">Congreso</th>
                                            <th className="px-3 py-3.5 text-right">
                                                Jurispr. / Otros
                                            </th>
                                            <th className="px-3 py-3.5 text-right">Cita literal</th>
                                            <th className="px-3 py-3.5 text-right">Falsos vig.</th>
                                            <th className="px-3 py-3.5 text-right">Tiempo</th>
                                            <th className="px-4 py-3.5 text-right">$/100q</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[#E5E3DF] font-mono tabular-nums">
                                        {rows.map((r, idx) => (
                                            <tr
                                                key={`${r.model}-${r.mode}`}
                                                className="transition-colors hover:bg-[#FAFAF9]"
                                            >
                                                <td className="px-4 py-3.5 text-[#8A867E]">
                                                    {idx + 1}
                                                </td>
                                                <td className="px-3 py-3.5 font-sans font-medium text-[#0F0E0D]">
                                                    {shortModelName(r.model)}
                                                </td>
                                                <td className="px-3 py-3.5 font-sans">
                                                    <span className="inline-flex items-center gap-1.5 text-xs text-[#33312C]">
                                                        <ModeShapeIcon mode={r.mode} size={10} />
                                                        {modeLabel(r.mode)}
                                                    </span>
                                                </td>
                                                <td className="px-3 py-3.5">
                                                    <MetricCell value={r.pass_rate} highlight />
                                                </td>
                                                <td className="px-3 py-3.5">
                                                    <MetricCell value={r.spij_pure_pass_rate} />
                                                </td>
                                                <td className="px-3 py-3.5">
                                                    <MetricCell
                                                        value={r.formal_congreso_pass_rate}
                                                    />
                                                </td>
                                                <td className="px-3 py-3.5">
                                                    <MetricCell value={r.out_of_index_pass_rate} />
                                                </td>
                                                <td className="px-3 py-3.5">
                                                    <MetricCell value={r.avg_quote_fidelity} />
                                                </td>
                                                <td
                                                    className={
                                                        r.false_valid_total > 0
                                                            ? 'px-3 py-3.5 text-right font-medium text-[#9B2C2C]'
                                                            : 'px-3 py-3.5 text-right font-medium text-[#1E5631]'
                                                    }
                                                >
                                                    {r.false_valid_total}
                                                </td>
                                                <td className="px-3 py-3.5 text-right text-[#5C5952]">
                                                    {(r.p50_latency_ms / 1000).toFixed(1)} s
                                                </td>
                                                <td className="px-4 py-3.5 text-right font-medium text-[#0F0E0D]">
                                                    ${r.cost_per_100_usd.toFixed(2)}
                                                </td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        )}
                    </div>

                    {/* Methodology & SHA-256 Reproducibility */}
                    <div className="grid gap-6 md:grid-cols-2">
                        <div className="rounded border border-[#E5E3DF] bg-white p-6">
                            <h3 className="font-serif text-2xl text-[#0F0E0D]">
                                Qué mide cada dimensión
                            </h3>
                            <ul className="mt-4 space-y-2 text-xs leading-relaxed text-[#5C5952]">
                                <li>
                                    <strong className="text-[#0F0E0D]">Leyes SPIJ:</strong> vigencia,
                                    derogaciones, artículos inexistentes y cita literal sin pistas.
                                </li>
                                <li>
                                    <strong className="text-[#0F0E0D]">Congreso:</strong> proyectos
                                    2026–2031 y conflictos verificados formalmente.
                                </li>
                                <li>
                                    <strong className="text-[#0F0E0D]">Jurispr. / Otros:</strong> 10
                                    casos fuera de las 85 leyes de lex7 (UIT/RMV 2026, CTS, Plenos
                                    Casatorios, Huatuco, Acuerdo TCP).
                                </li>
                                <li>
                                    <strong className="text-[#0F0E0D]">Rigor estadístico:</strong>{' '}
                                    pass@1 sobre 50 casos ciegos (1 corrida por configuración; IC
                                    95% Wilson visible al pasar sobre cada punto).
                                </li>
                            </ul>
                        </div>

                        <div className="rounded border border-[#E5E3DF] bg-[#F2F1F0]/70 p-6">
                            <div className="flex items-center justify-between">
                                <h3 className="font-serif text-2xl text-[#0F0E0D]">
                                    Reproducibilidad técnica (SHA-256)
                                </h3>
                                <ShieldCheck className="h-5 w-5 text-[#0F0E0D]" strokeWidth={1.35} />
                            </div>
                            <p className="mt-2 text-xs text-[#5C5952]">
                                Evaluador determinista en Rust (sin juez LLM) con hashes congelados
                                en Git antes de correr los modelos.
                            </p>

                            <div className="mt-4 space-y-2">
                                {sha256Sums.map((s) => (
                                    <div
                                        key={s.file}
                                        className="rounded border border-[#E5E3DF] bg-white px-3 py-2 font-mono text-[11px]"
                                    >
                                        <div className="font-medium text-[#0F0E0D]">{s.file}</div>
                                        <div className="truncate text-[#7A766D]">{s.hash}</div>
                                    </div>
                                ))}
                            </div>

                            <a
                                href="https://github.com/Benjacho/lex7/blob/main/data/bench/PREREG.md"
                                target="_blank"
                                rel="noreferrer"
                                className="mt-4 inline-flex items-center gap-1 font-mono text-[11px] text-[#0F0E0D] underline"
                            >
                                Código del evaluador y PREREG.md
                                <ExternalLink className="h-3 w-3" strokeWidth={1.4} />
                            </a>
                        </div>
                    </div>
                </div>
            </section>
        </SiteLayout>
    );
}
