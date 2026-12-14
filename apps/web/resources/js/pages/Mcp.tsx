import { Head } from '@inertiajs/react';
import { ExternalLink, Search } from 'lucide-react';
import { useState } from 'react';
import { McpConnectTabs } from '../components/McpConnectTabs';
import { SiteLayout } from '../layouts/SiteLayout';
import type { NormSummary, RefCheckResult, SearchHit, SnapshotMeta } from '../types/lex7';

interface McpPageProps {
    meta: SnapshotMeta;
    sampleNorms: NormSummary[];
    mcpUrl: string;
}

const TOOLS = [
    {
        name: 'Identificación de normas',
        desc: 'Reconoce nombres usuales ("LPAG", "TUO del IGV", "Ley 32069") y señala si fueron reemplazados.',
    },
    {
        name: 'Vigencia y texto oficial',
        desc: 'Devuelve el texto literal del SPIJ, si el artículo está vigente o derogado y alertas normativas.',
    },
    {
        name: 'Búsqueda en 10,963 artículos',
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

export default function Mcp({ meta, sampleNorms, mcpUrl }: McpPageProps) {
    const [query, setQuery] = useState('multas coercitivas');
    const [hits, setHits] = useState<SearchHit[]>([]);
    const [selected, setSelected] = useState<RefCheckResult | null>(null);
    const [searching, setSearching] = useState(false);

    const runSearch = async (q: string) => {
        if (!q.trim()) return;
        setSearching(true);
        try {
            const res = await fetch(`/api/v1/search?q=${encodeURIComponent(q)}&limit=6`);
            if (res.ok) {
                setHits((await res.json()) as SearchHit[]);
            }
        } finally {
            setSearching(false);
        }
    };

    const openHit = async (lawId: string, artNum: string) => {
        const res = await fetch(
            `/api/v1/articles/${encodeURIComponent(lawId)}/${encodeURIComponent(artNum)}`,
        );
        if (res.ok) {
            setSelected((await res.json()) as RefCheckResult);
        }
    };

    return (
        <SiteLayout meta={meta}>
            <Head title="Conectar a tu IA — lex7" />

            <section className="border-b border-[#E5E3DF] bg-[#FAFAF9] py-14">
                <div className="mx-auto max-w-[1280px] px-6 md:px-10">
                    <h1 className="font-serif text-4xl font-normal tracking-[-0.02em] text-[#0F0E0D] md:text-6xl">
                        Conecta lex7 a tu IA
                    </h1>
                    <p className="mt-2 max-w-2xl text-sm text-[#5C5952]">
                        Haz que Claude o tus sistemas consulten el texto oficial del SPIJ antes de
                        responder.
                    </p>
                </div>
            </section>

            <section className="py-12">
                <div className="mx-auto max-w-[1280px] space-y-14 px-6 md:px-10">
                    {/* Live Norm Search FIRST — useful for lawyers immediately */}
                    <div className="rounded border border-[#E5E3DF] bg-white p-6 md:p-8">
                        <div className="flex flex-col justify-between gap-4 md:flex-row md:items-end">
                            <div>
                                <h2 className="font-serif text-3xl font-normal text-[#0F0E0D]">
                                    Buscador de normas vigentes
                                </h2>
                                <p className="mt-1 text-xs text-[#5C5952]">
                                    Consulta {meta.articles_count.toLocaleString('es-PE')} artículos
                                    del SPIJ ({meta.laws_count} normas).
                                </p>
                            </div>
                            <div className="flex flex-wrap gap-2">
                                {[
                                    'multas coercitivas',
                                    'prescripción sancionadora',
                                    'MYPE UIT',
                                    'datos personales',
                                ].map((q) => (
                                    <button
                                        key={q}
                                        type="button"
                                        onClick={() => {
                                            setQuery(q);
                                            void runSearch(q);
                                        }}
                                        className="rounded border border-[#E5E3DF] bg-[#FAFAF9] px-2.5 py-1 text-xs text-[#5C5952] hover:border-[#0F0E0D] hover:text-[#0F0E0D]"
                                    >
                                        {q}
                                    </button>
                                ))}
                            </div>
                        </div>

                        <div className="mt-5 flex gap-2">
                            <div className="relative flex-1">
                                <Search
                                    className="pointer-events-none absolute left-3.5 top-3 h-4 w-4 text-[#7A766D]"
                                    strokeWidth={1.4}
                                />
                                <input
                                    type="text"
                                    value={query}
                                    onChange={(e) => setQuery(e.target.value)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Enter') void runSearch(query);
                                    }}
                                    placeholder="Ej. prescripción, multa coercitiva, silencio administrativo..."
                                    className="w-full rounded border border-[#E5E3DF] bg-[#FAFAF9] py-2.5 pl-10 pr-4 text-sm text-[#0F0E0D] focus:border-[#0F0E0D] focus:outline-none"
                                />
                            </div>
                            <button
                                type="button"
                                onClick={() => void runSearch(query)}
                                disabled={searching}
                                className="rounded bg-[#0F0E0D] px-5 py-2.5 text-sm font-medium text-[#FAFAF9] hover:bg-[#2A2825] disabled:opacity-50"
                            >
                                {searching ? 'Buscando...' : 'Buscar'}
                            </button>
                        </div>

                        {(hits.length > 0 || selected) && (
                            <div className="mt-6 grid gap-6 lg:grid-cols-12">
                                <div className="space-y-2.5 lg:col-span-6">
                                    {hits.map((h) => (
                                        <button
                                            key={`${h.law_id}-${h.art_num}`}
                                            type="button"
                                            onClick={() => void openHit(h.law_id, h.art_num)}
                                            className="block w-full rounded border border-[#E5E3DF] bg-[#FAFAF9] p-3.5 text-left transition-colors hover:border-[#0F0E0D]"
                                        >
                                            <div className="flex items-center justify-between font-mono text-[11px] text-[#7A766D]">
                                                <span>
                                                    {h.law_id} · Art. {h.art_num}
                                                </span>
                                                <span
                                                    className={
                                                        h.status === 'repealed'
                                                            ? 'text-[#9B2C2C]'
                                                            : 'text-[#1E5631]'
                                                    }
                                                >
                                                    {h.status === 'repealed' ? 'derogado' : 'vigente'}
                                                </span>
                                            </div>
                                            <div className="mt-1 text-xs font-medium text-[#0F0E0D]">
                                                {h.law_title}
                                            </div>
                                            <p className="mt-1 line-clamp-2 text-xs text-[#5C5952]">
                                                {h.snippet}
                                            </p>
                                        </button>
                                    ))}
                                </div>

                                <div className="lg:col-span-6">
                                    {selected ? (
                                        <div className="rounded border border-[#0F0E0D] bg-[#FAFAF9] p-5">
                                            <div className="flex items-start justify-between gap-3 border-b border-[#E5E3DF] pb-3">
                                                <div>
                                                    <div className="font-mono text-[11px] text-[#7A766D]">
                                                        {selected.law_id} · Art. {selected.article}
                                                    </div>
                                                    <h3 className="mt-0.5 font-serif text-xl text-[#0F0E0D]">
                                                        {selected.law_title}
                                                    </h3>
                                                </div>
                                                {selected.spij_url && (
                                                    <a
                                                        href={selected.spij_url}
                                                        target="_blank"
                                                        rel="noreferrer"
                                                        className="inline-flex items-center gap-1 font-mono text-[11px] underline"
                                                    >
                                                        SPIJ
                                                        <ExternalLink className="h-3 w-3" strokeWidth={1.4} />
                                                    </a>
                                                )}
                                            </div>

                                            <pre className="mt-3 max-h-60 overflow-y-auto whitespace-pre-wrap font-sans text-xs leading-relaxed text-[#0F0E0D]">
                                                {selected.text ?? selected.explanation}
                                            </pre>

                                            {selected.findings.length > 0 && (
                                                <div className="mt-4 space-y-2 border-t border-[#E5E3DF] pt-3">
                                                    <div className="text-[11px] font-medium text-[#2B3A67]">
                                                        Conflictos normativos verificados
                                                    </div>
                                                    {selected.findings.map((f) => (
                                                        <div
                                                            key={f.id}
                                                            className="rounded border border-[#D4DCEB] bg-[#EEF1F7] p-3 text-xs"
                                                        >
                                                            <div className="font-medium text-[#0F0E0D]">
                                                                {f.title}
                                                            </div>
                                                            <p className="mt-1 text-[11px] text-[#464A55]">
                                                                {f.summary}
                                                            </p>
                                                            {f.theorems.map((t) => (
                                                                <a
                                                                    key={t.name}
                                                                    href={t.github_url ?? '#'}
                                                                    target="_blank"
                                                                    rel="noreferrer"
                                                                    className="mt-1.5 inline-flex items-center gap-1 font-mono text-[10px] text-[#2B3A67] underline"
                                                                >
                                                                    Prueba formal (Lean 4)
                                                                    <ExternalLink className="h-2.5 w-2.5" />
                                                                </a>
                                                            ))}
                                                        </div>
                                                    ))}
                                                </div>
                                            )}
                                        </div>
                                    ) : (
                                        <div className="flex h-full min-h-[200px] items-center justify-center rounded border border-dashed border-[#D4D1CA] text-xs text-[#7A766D]">
                                            Selecciona un artículo para ver su texto oficial.
                                        </div>
                                    )}
                                </div>
                            </div>
                        )}
                    </div>

                    {/* Integration & Dev Docs */}
                    <div className="grid gap-8 lg:grid-cols-12">
                        <div className="lg:col-span-7">
                            <h2 className="mb-4 font-serif text-2xl font-normal text-[#0F0E0D]">
                                Conectar en Claude y ChatGPT
                            </h2>
                            <McpConnectTabs mcpUrl={mcpUrl} />
                        </div>

                        <div className="rounded border border-[#E5E3DF] bg-white p-6 lg:col-span-5">
                            <h3 className="font-serif text-2xl font-normal text-[#0F0E0D]">
                                Capacidades disponibles
                            </h3>
                            <div className="mt-4 divide-y divide-[#E5E3DF]">
                                {TOOLS.map((t) => (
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
