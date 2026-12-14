import {
    Bar,
    BarChart,
    CartesianGrid,
    Cell,
    ResponsiveContainer,
    Scatter,
    ScatterChart,
    Tooltip,
    XAxis,
    YAxis,
    ZAxis,
} from 'recharts';
import type { IndexRow } from '../types/lex7';

const MODE_LABELS: Record<string, string> = {
    raw: 'Sin herramientas',
    web_search: 'Web Search',
    lex7_mcp: 'lex7 MCP',
    'web_search+lex7_mcp': 'Híbrido (lex7 + Web)',
};

const MODE_COLORS_DARK: Record<string, string> = {
    'web_search+lex7_mcp': '#E5C687',
    lex7_mcp: '#FAF9F6',
    web_search: '#8C887E',
    raw: '#57544E',
};

const MODE_COLORS_LIGHT: Record<string, string> = {
    'web_search+lex7_mcp': '#1E5631',
    lex7_mcp: '#161614',
    web_search: '#8F8B80',
    raw: '#C5C0B5',
};

export function shortModelName(model: string): string {
    return model
        .replace('claude-cli/', 'Claude ')
        .replace('agy/gemini-4-hydrogen-medium', 'Gemini 4 Hydrogen')
        .replace('agy/', '')
        .replace('anthropic/', '')
        .replace('google/', '')
        .replace('openai/', '');
}

export function modeLabel(mode: string): string {
    return MODE_LABELS[mode] ?? mode;
}

export function ParetoChart({ rows, dark = false }: { rows: IndexRow[]; dark?: boolean }) {
    const colors = dark ? MODE_COLORS_DARK : MODE_COLORS_LIGHT;
    const data = rows.map((r) => ({
        name: `${shortModelName(r.model)} · ${modeLabel(r.mode)}`,
        cost: Number(r.cost_per_100_usd.toFixed(2)),
        pass: Number((r.pass_rate * 100).toFixed(1)),
        p50: Number((r.p50_latency_ms / 1000).toFixed(1)),
        mode: r.mode,
    }));

    const gridColor = dark ? '#262522' : '#E6E3DC';
    const axisColor = dark ? '#8F8B80' : '#6E6B63';

    return (
        <div className="h-[300px] w-full">
            <ResponsiveContainer width="100%" height="100%">
                <ScatterChart margin={{ top: 16, right: 24, bottom: 24, left: 4 }}>
                    <CartesianGrid stroke={gridColor} strokeDasharray="2 3" />
                    <XAxis
                        type="number"
                        dataKey="cost"
                        name="Costo"
                        unit="$"
                        tick={{ fill: axisColor, fontSize: 11, fontFamily: 'JetBrains Mono' }}
                        stroke={gridColor}
                        label={{
                            value: 'Costo por 100 consultas (USD · menor es mejor)',
                            position: 'bottom',
                            offset: 6,
                            fill: axisColor,
                            fontSize: 11,
                        }}
                    />
                    <YAxis
                        type="number"
                        dataKey="pass"
                        name="Precisión"
                        unit="%"
                        domain={[0, 105]}
                        tick={{ fill: axisColor, fontSize: 11, fontFamily: 'JetBrains Mono' }}
                        stroke={gridColor}
                    />
                    <ZAxis type="number" dataKey="p50" range={[90, 260]} name="p50 (s)" />
                    <Tooltip
                        cursor={{ strokeDasharray: '3 3', stroke: axisColor }}
                        content={({ active, payload }) => {
                            if (!active || !payload?.length) return null;
                            const pt = payload[0].payload as {
                                name: string;
                                cost: number;
                                pass: number;
                                p50: number;
                            };
                            return (
                                <div className="rounded-sm border border-[#2A2926] bg-[#161614] px-3.5 py-2.5 text-xs text-[#FAF9F6] shadow-lg">
                                    <div className="font-medium">{pt.name}</div>
                                    <div className="mt-1.5 flex gap-4 font-mono text-[11px] text-[#C8C4BA]">
                                        <span>Precisión: {pt.pass}%</span>
                                        <span>${pt.cost}/100q</span>
                                        <span>p50: {pt.p50}s</span>
                                    </div>
                                </div>
                            );
                        }}
                    />
                    <Scatter data={data}>
                        {data.map((entry) => (
                            <Cell
                                key={entry.name}
                                fill={colors[entry.mode] ?? (dark ? '#FAF9F6' : '#161614')}
                                stroke={dark ? '#111110' : '#FAF9F6'}
                                strokeWidth={1.5}
                            />
                        ))}
                    </Scatter>
                </ScatterChart>
            </ResponsiveContainer>
        </div>
    );
}

export function PassBarChart({ rows, dark = false }: { rows: IndexRow[]; dark?: boolean }) {
    const colors = dark ? MODE_COLORS_DARK : MODE_COLORS_LIGHT;
    const data = rows.map((r) => ({
        label: `${shortModelName(r.model)} (${modeLabel(r.mode)})`,
        pass: Number((r.pass_rate * 100).toFixed(1)),
        mode: r.mode,
    }));

    const gridColor = dark ? '#262522' : '#E6E3DC';
    const axisColor = dark ? '#A39F95' : '#5E5C55';

    return (
        <div className="h-[300px] w-full">
            <ResponsiveContainer width="100%" height="100%">
                <BarChart data={data} layout="vertical" margin={{ top: 8, right: 24, bottom: 8, left: 16 }}>
                    <CartesianGrid stroke={gridColor} horizontal={false} strokeDasharray="2 3" />
                    <XAxis
                        type="number"
                        domain={[0, 100]}
                        unit="%"
                        tick={{ fill: axisColor, fontSize: 11, fontFamily: 'JetBrains Mono' }}
                        stroke={gridColor}
                    />
                    <YAxis
                        type="category"
                        dataKey="label"
                        width={205}
                        tick={{ fill: axisColor, fontSize: 11 }}
                        stroke={gridColor}
                    />
                    <Tooltip
                        formatter={(value) => [`${String(value)}%`, 'Precisión total']}
                        contentStyle={{
                            backgroundColor: '#161614',
                            borderColor: '#2A2926',
                            color: '#FAF9F6',
                            fontSize: '12px',
                        }}
                    />
                    <Bar dataKey="pass" radius={[0, 2, 2, 0]} barSize={18}>
                        {data.map((entry) => (
                            <Cell key={entry.label} fill={colors[entry.mode] ?? '#161614'} />
                        ))}
                    </Bar>
                </BarChart>
            </ResponsiveContainer>
        </div>
    );
}
