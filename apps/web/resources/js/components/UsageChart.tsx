import {
    Bar,
    BarChart,
    CartesianGrid,
    ResponsiveContainer,
    Tooltip,
    XAxis,
    YAxis,
} from 'recharts';

interface DailyBucket {
    key: string;
    label: string;
    calls: number;
}

interface UsageChartProps {
    timestamps: string[];
    days?: number;
}

function localDayKey(date: Date): string {
    const y = date.getFullYear();
    const m = String(date.getMonth() + 1).padStart(2, '0');
    const d = String(date.getDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
}

export function buildDailySeries(timestamps: string[], days = 14): DailyBucket[] {
    const counts = new Map<string, number>();
    for (const ts of timestamps) {
        const d = new Date(ts);
        if (Number.isNaN(d.getTime())) continue;
        const key = localDayKey(d);
        counts.set(key, (counts.get(key) ?? 0) + 1);
    }

    const now = new Date();
    const out: DailyBucket[] = [];
    for (let i = days - 1; i >= 0; i--) {
        const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() - i);
        const key = localDayKey(d);
        const label = d.toLocaleDateString('es-PE', {
            day: 'numeric',
            month: 'short',
        });
        out.push({
            key,
            label,
            calls: counts.get(key) ?? 0,
        });
    }
    return out;
}

export function countCallsToday(timestamps: string[]): number {
    const todayKey = localDayKey(new Date());
    let total = 0;
    for (const ts of timestamps) {
        const d = new Date(ts);
        if (!Number.isNaN(d.getTime()) && localDayKey(d) === todayKey) {
            total += 1;
        }
    }
    return total;
}

export function UsageChart({ timestamps, days = 14 }: UsageChartProps) {
    const data = buildDailySeries(timestamps, days);
    const maxCalls = Math.max(1, ...data.map((d) => d.calls));

    return (
        <div className="h-[210px] w-full">
            <ResponsiveContainer width="100%" height="100%">
                <BarChart data={data} margin={{ top: 8, right: 6, left: -24, bottom: 0 }}>
                    <CartesianGrid
                        vertical={false}
                        stroke="#EFECE6"
                        strokeDasharray="2 3"
                    />
                    <XAxis
                        dataKey="label"
                        axisLine={false}
                        tickLine={false}
                        interval="preserveStartEnd"
                        minTickGap={24}
                        tick={{ fontSize: 10, fill: '#8A867E', fontFamily: 'JetBrains Mono' }}
                    />
                    <YAxis
                        allowDecimals={false}
                        domain={[0, Math.max(4, Math.ceil(maxCalls * 1.15))]}
                        axisLine={false}
                        tickLine={false}
                        tick={{ fontSize: 10, fill: '#8A867E', fontFamily: 'JetBrains Mono' }}
                    />
                    <Tooltip
                        cursor={{ fill: '#F2F1F0' }}
                        contentStyle={{
                            backgroundColor: '#0F0E0D',
                            border: 'none',
                            borderRadius: '4px',
                            padding: '8px 10px',
                            color: '#FAFAF9',
                            fontSize: '11px',
                            fontFamily: 'Inter, sans-serif',
                        }}
                        labelStyle={{
                            color: '#A8A49B',
                            fontSize: '10px',
                            marginBottom: '2px',
                            fontFamily: 'JetBrains Mono, monospace',
                        }}
                        formatter={(value: unknown) => [
                            `${Number(value ?? 0)} consultas`,
                            'Verificaciones',
                        ]}
                    />
                    <Bar
                        dataKey="calls"
                        fill="#0F0E0D"
                        radius={[2, 2, 0, 0]}
                        maxBarSize={26}
                    />
                </BarChart>
            </ResponsiveContainer>
        </div>
    );
}
