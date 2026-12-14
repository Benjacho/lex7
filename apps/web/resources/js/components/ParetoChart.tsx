import { useMemo, useState } from 'react';
import {
    Bar,
    BarChart,
    CartesianGrid,
    Cell,
    ComposedChart,
    LabelList,
    Line,
    ResponsiveContainer,
    Scatter,
    Tooltip,
    XAxis,
    YAxis,
} from 'recharts';
import type { IndexRow } from '../types/lex7';

const MODE_LABELS: Record<string, string> = {
    raw: 'Sin herramientas',
    web_search: 'Búsqueda web',
    lex7_mcp: 'Solo lex7',
    'web_search+lex7_mcp': 'Híbrido (lex7 + Web)',
};

const MODE_SHORT: Record<string, string> = {
    raw: 'Sin herr.',
    web_search: 'Web',
    lex7_mcp: 'lex7',
    'web_search+lex7_mcp': 'lex7 + Web',
};

export const MODE_COLORS_LIGHT: Record<string, string> = {
    'web_search+lex7_mcp': '#1E5631',
    lex7_mcp: '#0F0E0D',
    web_search: '#B47B2B',
    raw: '#B8B3A8',
};

export const MODE_COLORS_DARK: Record<string, string> = {
    'web_search+lex7_mcp': '#7ED09A',
    lex7_mcp: '#FAFAF9',
    web_search: '#E0A85C',
    raw: '#68645D',
};

export function shortModelName(model: string): string {
    return model
        .replace('claude-cli/sonnet', 'Claude Sonnet')
        .replace('claude-cli/haiku', 'Claude Haiku')
        .replace('claude-cli/', 'Claude ')
        .replace('agy/gemini-4-hydrogen-medium', 'Gemini 4 Hydrogen')
        .replace('agy/', '')
        .replace('anthropic/', '')
        .replace('google/', '')
        .replace('openai/', '');
}

export function compactModelLabel(model: string, mode: string): string {
    const m = shortModelName(model)
        .replace('Claude ', '')
        .replace('Gemini 4 Hydrogen', 'Gemini 4');
    return `${m} (${MODE_SHORT[mode] ?? mode})`;
}

export function modeLabel(mode: string): string {
    return MODE_LABELS[mode] ?? mode;
}

interface ScatterPoint {
    id: string;
    name: string;
    shortLabel: string;
    x: number;
    y: number;
    cost: number;
    p50: number;
    falseValid: number;
    mode: string;
    onFrontier: boolean;
}

/** Compute the upper-left Pareto frontier (minimize x, maximize y). */
function computeFrontier(points: ScatterPoint[]): ScatterPoint[] {
    const sorted = [...points].sort((a, b) => a.x - b.x || b.y - a.y);
    const frontier: ScatterPoint[] = [];
    let bestY = -1;
    for (const pt of sorted) {
        if (pt.y > bestY) {
            frontier.push(pt);
            bestY = pt.y;
        }
    }
    return frontier;
}

export function ModeLegend({ dark = false }: { dark?: boolean }) {
    const colors = dark ? MODE_COLORS_DARK : MODE_COLORS_LIGHT;
    const items: Array<keyof typeof MODE_LABELS> = [
        'web_search+lex7_mcp',
        'lex7_mcp',
        'web_search',
        'raw',
    ];
    return (
        <div className="flex flex-wrap items-center gap-x-5 gap-y-2 text-[11px]">
            {items.map((m) => (
                <div key={m} className="inline-flex items-center gap-1.5">
                    <span
                        className="inline-block h-2.5 w-2.5 rounded-full"
                        style={{ backgroundColor: colors[m] }}
                    />
                    <span className={dark ? 'text-white/70' : 'text-[#5C5952]'}>
                        {MODE_LABELS[m]}
                    </span>
                </div>
            ))}
        </div>
    );
}

interface IntelligenceChartProps {
    rows: IndexRow[];
    dark?: boolean;
    defaultView?: 'cost' | 'speed' | 'ranking';
    height?: number;
}

export function IntelligenceChart({
    rows,
    dark = false,
    defaultView = 'cost',
    height = 360,
}: IntelligenceChartProps) {
    const [view, setView] = useState<'cost' | 'speed' | 'ranking'>(defaultView);
    const colors = dark ? MODE_COLORS_DARK : MODE_COLORS_LIGHT;
    const gridColor = dark ? 'rgba(255,255,255,0.08)' : '#EAE7E1';
    const axisColor = dark ? 'rgba(255,255,255,0.55)' : '#6E6A62';
    const frontierStroke = dark ? 'rgba(126,208,154,0.55)' : 'rgba(30,86,49,0.45)';

    const { points, frontier } = useMemo(() => {
        const pts: ScatterPoint[] = rows.map((r) => {
            const cost = Number(r.cost_per_100_usd.toFixed(2));
            const p50 = Number((r.p50_latency_ms / 1000).toFixed(1));
            return {
                id: `${r.model}-${r.mode}`,
                name: `${shortModelName(r.model)} · ${modeLabel(r.mode)}`,
                shortLabel: compactModelLabel(r.model, r.mode),
                x: view === 'speed' ? p50 : cost,
                y: Number((r.pass_rate * 100).toFixed(1)),
                cost,
                p50,
                falseValid: r.false_valid_total,
                mode: r.mode,
                onFrontier: false,
            };
        });
        const fr = computeFrontier(pts);
        const frIds = new Set(fr.map((f) => f.id));
        for (const p of pts) {
            p.onFrontier = frIds.has(p.id);
        }
        return { points: pts, frontier: fr };
    }, [rows, view]);

    const rankingData = useMemo(
        () =>
            [...rows]
                .sort((a, b) => b.pass_rate - a.pass_rate || a.cost_per_100_usd - b.cost_per_100_usd)
                .map((r) => ({
                    id: `${r.model}-${r.mode}`,
                    shortLabel: compactModelLabel(r.model, r.mode),
                    name: `${shortModelName(r.model)} · ${modeLabel(r.mode)}`,
                    pass: Math.round(r.pass_rate * 100),
                    cost: Number(r.cost_per_100_usd.toFixed(2)),
                    p50: Number((r.p50_latency_ms / 1000).toFixed(1)),
                    mode: r.mode,
                })),
        [rows],
    );

    const maxX = useMemo(() => {
        const m = Math.max(...points.map((p) => p.x), 1);
        return view === 'speed' ? Math.ceil((m + 8) / 10) * 10 : Math.ceil(m + 1.5);
    }, [points, view]);

    const tabBtn = (id: 'cost' | 'speed' | 'ranking', label: string) => {
        const active = view === id;
        return (
            <button
                type="button"
                onClick={() => setView(id)}
                className={
                    active
                        ? dark
                            ? 'rounded bg-[#FAFAF9] px-3 py-1.5 text-xs font-medium text-[#0F0E0D]'
                            : 'rounded bg-[#0F0E0D] px-3 py-1.5 text-xs font-medium text-[#FAFAF9]'
                        : dark
                          ? 'rounded px-3 py-1.5 text-xs text-white/60 transition-colors hover:text-[#FAFAF9]'
                          : 'rounded px-3 py-1.5 text-xs text-[#5C5952] transition-colors hover:text-[#0F0E0D]'
                }
            >
                {label}
            </button>
        );
    };

    return (
        <div className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div
                    className={
                        dark
                            ? 'inline-flex rounded border border-white/10 bg-[#0F0E0D] p-1'
                            : 'inline-flex rounded border border-[#E5E3DF] bg-[#F2F1F0] p-1'
                    }
                >
                    {tabBtn('cost', 'Precisión vs. Costo')}
                    {tabBtn('speed', 'Precisión vs. Velocidad')}
                    {tabBtn('ranking', 'Ranking General')}
                </div>

                <ModeLegend dark={dark} />
            </div>

            {view === 'ranking' ? (
                <div style={{ height }} className="w-full">
                    <ResponsiveContainer width="100%" height="100%">
                        <BarChart
                            data={rankingData}
                            margin={{ top: 24, right: 16, bottom: 68, left: 4 }}
                        >
                            <CartesianGrid stroke={gridColor} vertical={false} strokeDasharray="2 3" />
                            <XAxis
                                dataKey="shortLabel"
                                interval={0}
                                angle={-28}
                                textAnchor="end"
                                height={72}
                                tick={{ fill: axisColor, fontSize: 11 }}
                                stroke={gridColor}
                            />
                            <YAxis
                                domain={[0, 105]}
                                unit="%"
                                tick={{ fill: axisColor, fontSize: 11, fontFamily: 'JetBrains Mono' }}
                                stroke={gridColor}
                            />
                            <Tooltip
                                cursor={{ fill: dark ? 'rgba(255,255,255,0.04)' : 'rgba(15,14,13,0.04)' }}
                                content={({ active, payload }) => {
                                    if (!active || !payload?.length) return null;
                                    const d = payload[0].payload as (typeof rankingData)[number];
                                    return (
                                        <div className="rounded border border-white/15 bg-[#0F0E0D] px-3.5 py-2.5 text-xs text-[#FAFAF9] shadow-lg">
                                            <div className="font-medium">{d.name}</div>
                                            <div className="mt-1.5 flex gap-3 font-mono text-[11px] text-white/75">
                                                <span>{d.pass}%</span>
                                                <span>${d.cost}/100q</span>
                                                <span>{d.p50}s</span>
                                            </div>
                                        </div>
                                    );
                                }}
                            />
                            <Bar dataKey="pass" radius={[3, 3, 0, 0]} maxBarSize={42}>
                                <LabelList
                                    dataKey="pass"
                                    position="top"
                                    formatter={(v) => `${String(v)}%`}
                                    style={{
                                        fill: dark ? '#FAFAF9' : '#0F0E0D',
                                        fontSize: 11,
                                        fontFamily: 'JetBrains Mono',
                                        fontWeight: 500,
                                    }}
                                />
                                {rankingData.map((entry) => (
                                    <Cell
                                        key={entry.id}
                                        fill={colors[entry.mode] ?? '#0F0E0D'}
                                    />
                                ))}
                            </Bar>
                        </BarChart>
                    </ResponsiveContainer>
                </div>
            ) : (
                <div className="w-full">
                    <div
                        className={
                            dark
                                ? 'mb-1 text-right font-mono text-[10px] uppercase tracking-wider text-[#7ED09A]/85'
                                : 'mb-1 text-right font-mono text-[10px] uppercase tracking-wider text-[#1E5631]/85'
                        }
                    >
                        ↖ Frontera óptima (más preciso, {view === 'speed' ? 'más rápido' : 'más barato'})
                    </div>

                    <div style={{ height }} className="w-full">
                        <ResponsiveContainer width="100%" height="100%">
                            <ComposedChart margin={{ top: 22, right: 36, bottom: 28, left: 4 }}>
                                <CartesianGrid stroke={gridColor} strokeDasharray="2 3" />
                                <XAxis
                                    type="number"
                                    dataKey="x"
                                    domain={[0, maxX]}
                                    tickFormatter={(v) => (view === 'cost' ? `$${v}` : `${v}s`)}
                                    tick={{ fill: axisColor, fontSize: 11, fontFamily: 'JetBrains Mono' }}
                                    stroke={gridColor}
                                    label={{
                                        value:
                                            view === 'speed'
                                                ? 'Tiempo mediano por consulta (segundos · menor es mejor)'
                                                : 'Costo por 100 consultas (USD · menor es mejor)',
                                        position: 'bottom',
                                        offset: 8,
                                        fill: axisColor,
                                        fontSize: 11,
                                    }}
                                />
                                <YAxis
                                    type="number"
                                    dataKey="y"
                                    domain={[0, 108]}
                                    ticks={[0, 25, 50, 75, 100]}
                                    unit="%"
                                    tick={{ fill: axisColor, fontSize: 11, fontFamily: 'JetBrains Mono' }}
                                    stroke={gridColor}
                                />
                                <Tooltip
                                    cursor={{ strokeDasharray: '3 3', stroke: axisColor }}
                                    content={({ active, payload }) => {
                                        if (!active || !payload?.length) return null;
                                        const pt = payload[0].payload as ScatterPoint;
                                        return (
                                            <div className="rounded border border-white/15 bg-[#0F0E0D] px-3.5 py-2.5 text-xs text-[#FAFAF9] shadow-lg">
                                                <div className="font-medium">{pt.name}</div>
                                                <div className="mt-1.5 flex flex-wrap gap-3 font-mono text-[11px] text-white/80">
                                                    <span>Precisión: {pt.y}%</span>
                                                    <span>${pt.cost}/100q</span>
                                                    <span>p50: {pt.p50}s</span>
                                                    <span>Falsos vig.: {pt.falseValid}</span>
                                                </div>
                                                {pt.onFrontier && (
                                                    <div className="mt-1 font-mono text-[10px] text-[#7ED09A]">
                                                        ★ En la frontera de Pareto
                                                    </div>
                                                )}
                                            </div>
                                        );
                                    }}
                                />

                                {/* Pareto Frontier dashed line */}
                                <Line
                                    data={frontier}
                                    type="monotone"
                                    dataKey="y"
                                    stroke={frontierStroke}
                                    strokeWidth={2}
                                    strokeDasharray="5 4"
                                    dot={false}
                                    activeDot={false}
                                    isAnimationActive={false}
                                    legendType="none"
                                />

                                {/* Model points with clean non-overlapping direct labels */}
                                <Scatter
                                    data={points}
                                    dataKey="y"
                                    isAnimationActive={false}
                                    shape={(rawProps: unknown) => {
                                        const props = rawProps as {
                                            cx?: number;
                                            cy?: number;
                                            payload?: ScatterPoint;
                                        };
                                        const cx = props.cx ?? 0;
                                        const cy = props.cy ?? 0;
                                        const pt = props.payload;
                                        if (!pt) return <g />;
                                        const fill = colors[pt.mode] ?? '#0F0E0D';
                                        const r = pt.onFrontier ? 6.5 : 5;
                                        const showLabel =
                                            pt.mode === 'web_search+lex7_mcp' ||
                                            (pt.onFrontier && pt.y >= 80) ||
                                            (pt.mode === 'web_search' && pt.y >= 50);

                                        // Smart label placement to avoid overlap near the top-left frontier
                                        let dx = 10;
                                        let dy = 4;
                                        let anchor: 'start' | 'middle' | 'end' = 'start';
                                        if (pt.y >= 99) {
                                            dx = 0;
                                            dy = -12;
                                            anchor = 'middle';
                                        } else if (pt.y >= 94 && pt.x < 1.5) {
                                            dx = 8;
                                            dy = 12;
                                            anchor = 'start';
                                        } else if (pt.mode === 'lex7_mcp' && pt.x < 1.5) {
                                            dx = 8;
                                            dy = 15;
                                            anchor = 'start';
                                        } else if (pt.x > maxX * 0.72) {
                                            dx = -10;
                                            dy = 4;
                                            anchor = 'end';
                                        }

                                        return (
                                            <g>
                                                <circle
                                                    cx={cx}
                                                    cy={cy}
                                                    r={r}
                                                    fill={fill}
                                                    stroke={dark ? '#0F0E0D' : '#FAFAF9'}
                                                    strokeWidth={2}
                                                />
                                                {showLabel && (
                                                    <text
                                                        x={cx + dx}
                                                        y={cy + dy}
                                                        textAnchor={anchor}
                                                        fill={dark ? 'rgba(250,250,249,0.88)' : '#1F1E1C'}
                                                        fontSize={10.5}
                                                        fontFamily="Inter, sans-serif"
                                                        fontWeight={pt.onFrontier ? 600 : 400}
                                                    >
                                                        {pt.shortLabel}
                                                    </text>
                                                )}
                                            </g>
                                        );
                                    }}
                                />
                            </ComposedChart>
                        </ResponsiveContainer>
                    </div>
                </div>
            )}
        </div>
    );
}

export function ParetoChart({ rows, dark = false }: { rows: IndexRow[]; dark?: boolean }) {
    return <IntelligenceChart rows={rows} dark={dark} defaultView="cost" height={330} />;
}

export function PassBarChart({ rows, dark = false }: { rows: IndexRow[]; dark?: boolean }) {
    return <IntelligenceChart rows={rows} dark={dark} defaultView="ranking" height={330} />;
}
