import { Head } from '@inertiajs/react';
import {
    AlertTriangle,
    Check,
    CheckCircle2,
    Copy,
    ExternalLink,
    FileText,
    Lock,
    Scale,
    Upload,
    XCircle,
} from 'lucide-react';
import mammoth from 'mammoth';
import { type ChangeEvent, useState } from 'react';
import { SiteLayout } from '../layouts/SiteLayout';
import type { RefCheckResult, SnapshotMeta, VerifyReport } from '../types/lex7';

interface AuditorProps {
    meta: SnapshotMeta;
}

const PRESET_BRIEFS = [
    {
        title: 'Memorándum con 6 citas (caso real)',
        text: `MEMORÁNDUM LEGAL — REVISIÓN NORMATIVA\n\n1. Conforme al art. 51 de la Constitución de 1993, la Constitución prevalece sobre toda norma legal.\n2. En materia de valores mobiliarios, invocamos el art. 285 de la Ley 27287.\n3. Para operaciones del sistema financiero, se aplica el art. 290 de la Ley 26702.\n4. Respecto al crédito fiscal de exportación, corresponde el art. 34-A del TUO del IGV.\n5. En ejecución administrativa, se cita el art. 210 del D.S. 006-2026-JUS ante el OSCE.\n6. En contrataciones públicas, resulta aplicable el art. 89 de la Ley 32069.`,
    },
    {
        title: 'Escrito administrativo (LPAG 2026 + CPC)',
        text: `SOLICITA PRESCRIPCIÓN Y EJECUCIÓN\n\nAl amparo del artículo 252 del D.S. 006-2026-JUS solicitamos declarar la prescripción de la potestad sancionadora. Asimismo, conforme al artículo 194 del TUO de la LPAG en concordancia con el artículo 713 del Código Procesal Civil, la resolución firme constituye título de ejecución. Finalmente, invocamos el artículo 40 de la Ley 29733 frente al artículo 130 del D.S. 016-2024-JUS.`,
    },
];

export default function Auditor({ meta }: AuditorProps) {
    const [text, setText] = useState(PRESET_BRIEFS[0].text);
    const [fileName, setFileName] = useState<string | null>(null);
    const [report, setReport] = useState<VerifyReport | null>(null);
    const [elapsedMs, setElapsedMs] = useState<number | null>(null);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [selectedArt, setSelectedArt] = useState<RefCheckResult | null>(null);
    const [loadingArt, setLoadingArt] = useState(false);
    const [copiedFix, setCopiedFix] = useState(false);

    const handleFileUpload = async (e: ChangeEvent<HTMLInputElement>) => {
        const file = e.target.files?.[0];
        if (!file) return;
        setError(null);
        setFileName(file.name);

        try {
            if (file.name.toLowerCase().endsWith('.docx')) {
                const buffer = await file.arrayBuffer();
                const result = await mammoth.extractRawText({ arrayBuffer: buffer });
                setText(result.value);
                await runVerify(result.value);
            } else {
                const raw = await file.text();
                setText(raw);
                await runVerify(raw);
            }
        } catch {
            setError('No se pudo leer el archivo. Sube un .docx o .txt válido.');
        }
    };

    const runVerify = async (sourceText: string) => {
        if (!sourceText.trim()) return;
        setLoading(true);
        setError(null);
        setSelectedArt(null);
        const t0 = performance.now();
        try {
            const res = await fetch('/api/v1/verify', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ text: sourceText }),
            });
            if (!res.ok) {
                throw new Error('Error al verificar citas.');
            }
            const data = (await res.json()) as VerifyReport;
            setReport(data);
            setElapsedMs(Math.max(1, Math.round(performance.now() - t0)));
        } catch {
            setError('No se pudo conectar con el motor de verificación.');
        } finally {
            setLoading(false);
        }
    };

    const inspectArticle = async (lawId: string, article: string) => {
        setLoadingArt(true);
        try {
            const res = await fetch(
                `/api/v1/articles/${encodeURIComponent(lawId)}/${encodeURIComponent(article)}`,
            );
            if (res.ok) {
                const data = (await res.json()) as RefCheckResult;
                setSelectedArt(data);
            }
        } finally {
            setLoadingArt(false);
        }
    };

    const copyCorrectionPrompt = async () => {
        if (!report) return;
        const lines = report.issues.map(
            (i, idx) =>
                `${idx + 1}. [${i.level.toUpperCase()}] ${i.title} (cita: "${i.quote}") — ${i.explanation}${i.suggestion ? ` Sugerencia: ${i.suggestion}` : ''}`,
        );
        const prompt = `Revisa y corrige el siguiente borrador legal peruano resolviendo únicamente los problemas normativos detectados contra el SPIJ (${report.snapshot}):\n\n${lines.join('\n')}`;
        try {
            await navigator.clipboard.writeText(prompt);
            setCopiedFix(true);
            setTimeout(() => setCopiedFix(false), 2000);
        } catch {
            // Clipboard unavailable
        }
    };

    return (
        <SiteLayout meta={meta}>
            <Head title="Auditor de Escritos — lex7" />

            <section className="border-b border-[#E5E3DF] bg-[#FAFAF9] py-14">
                <div className="mx-auto flex max-w-[1280px] flex-col justify-between gap-4 px-6 md:flex-row md:items-end md:px-10">
                    <div>
                        <h1 className="font-serif text-4xl font-normal tracking-[-0.02em] text-[#0F0E0D] md:text-5xl">
                            Auditor de escritos
                        </h1>
                        <p className="mt-2 text-sm text-[#5C5952]">
                            Sube un <code className="font-mono">.docx</code> o pega tu borrador.
                        </p>
                    </div>

                    <div className="inline-flex items-center gap-2 rounded border border-[#E5E3DF] bg-[#F2F1F0] px-3 py-1.5 text-xs text-[#5C5952]">
                        <Lock className="h-3.5 w-3.5 text-[#0F0E0D]" strokeWidth={1.4} />
                        Lectura local · Sin almacenamiento
                    </div>
                </div>
            </section>

            <section className="py-10">
                <div className="mx-auto grid max-w-[1280px] gap-8 px-6 md:px-10 lg:grid-cols-12">
                    {/* Input Column */}
                    <div className="space-y-4 lg:col-span-6">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex flex-wrap gap-2">
                                {PRESET_BRIEFS.map((p) => (
                                    <button
                                        key={p.title}
                                        type="button"
                                        onClick={() => {
                                            setFileName(null);
                                            setText(p.text);
                                            void runVerify(p.text);
                                        }}
                                        className="rounded-sm border border-[#E6E3DC] bg-white px-2.5 py-1.5 text-xs text-[#5E5C55] transition-colors hover:border-[#161614] hover:text-[#161614]"
                                    >
                                        {p.title}
                                    </button>
                                ))}
                            </div>

                            <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-[#161614] bg-white px-3 py-1.5 text-xs font-medium text-[#161614] transition-colors hover:bg-[#161614] hover:text-[#FAF9F6]">
                                <Upload className="h-3.5 w-3.5" />
                                Subir .docx / .txt
                                <input
                                    type="file"
                                    accept=".docx,.txt,.md"
                                    onChange={(e) => void handleFileUpload(e)}
                                    className="hidden"
                                />
                            </label>
                        </div>

                        {fileName && (
                            <div className="flex items-center gap-2 font-mono text-xs text-[#5E5C55]">
                                <FileText className="h-3.5 w-3.5" />
                                Archivo cargado localmente: <strong className="text-[#161614]">{fileName}</strong>
                            </div>
                        )}

                        <textarea
                            value={text}
                            onChange={(e) => setText(e.target.value)}
                            rows={16}
                            className="w-full rounded-sm border border-[#E6E3DC] bg-white p-4 font-sans text-sm leading-relaxed text-[#161614] focus:border-[#161614] focus:outline-none"
                            placeholder="Pega aquí tu escrito legal o sube un documento .docx..."
                        />

                        {error && (
                            <div className="rounded-sm border border-[#E8C5C5] bg-[#FDF2F2] px-3.5 py-2.5 text-xs text-[#9B2C2C]">
                                {error}
                            </div>
                        )}

                        <div className="flex items-center justify-between">
                            <span className="font-mono text-[11px] text-[#7A766D]">
                                {text.length.toLocaleString('es-PE')} caracteres
                            </span>
                            <button
                                type="button"
                                disabled={loading || !text.trim()}
                                onClick={() => void runVerify(text)}
                                className="inline-flex items-center gap-2 rounded-sm bg-[#161614] px-5 py-2.5 text-sm font-medium text-[#FAF9F6] transition-colors hover:bg-[#2E2D2A] disabled:opacity-50"
                            >
                                {loading ? 'Auditando...' : 'Auditar documento'}
                            </button>
                        </div>
                    </div>

                    {/* Results + Official SPIJ Inspector */}
                    <div className="space-y-6 lg:col-span-6">
                        {!report ? (
                            <div className="flex h-full min-h-[380px] flex-col items-center justify-center rounded-sm border border-dashed border-[#D8D4C9] bg-[#F3F1EC]/50 p-10 text-center">
                                <Scale className="h-7 w-7 text-[#7A766D]" />
                                <h2 className="mt-4 font-serif text-2xl text-[#161614]">
                                    Listo para verificar
                                </h2>
                                <p className="mt-2 max-w-sm text-xs leading-relaxed text-[#5E5C55]">
                                    Haz clic en &ldquo;Auditar documento&rdquo; o sube un{' '}
                                    <code className="font-mono">.docx</code>. Podrás inspeccionar el
                                    texto oficial verbatim del SPIJ y los teoremas Lean 4 de cada
                                    artículo citado.
                                </p>
                            </div>
                        ) : (
                            <>
                        <div className="grid grid-cols-4 gap-px border border-[#E5E3DF] bg-[#E5E3DF]">
                            <div className="bg-white p-3.5">
                                <div className="font-mono text-xl font-medium text-[#9B2C2C]">
                                    {report.critical_count}
                                </div>
                                <div className="text-[11px] text-[#5C5952]">Con error</div>
                            </div>
                            <div className="bg-white p-3.5">
                                <div className="font-mono text-xl font-medium text-[#8A5A00]">
                                    {report.warning_count}
                                </div>
                                <div className="text-[11px] text-[#5C5952]">Advertencias</div>
                            </div>
                            <div className="bg-white p-3.5">
                                <div className="font-mono text-xl font-medium text-[#1E5631]">
                                    {report.live_citations_count}
                                </div>
                                <div className="text-[11px] text-[#5C5952]">Vigentes</div>
                            </div>
                            <div className="bg-white p-3.5">
                                <div className="font-mono text-xl font-medium text-[#0F0E0D]">
                                    {elapsedMs ?? 1} ms
                                </div>
                                <div className="text-[11px] text-[#5C5952]">Revisión</div>
                            </div>
                        </div>

                                {report.issues.length > 0 && (
                                    <div className="flex items-center justify-between">
                                        <h2 className="font-mono text-[11px] uppercase tracking-[0.14em] text-[#7A766D]">
                                            Hallazgos detectados ({report.issues.length})
                                        </h2>
                                        <button
                                            type="button"
                                            onClick={() => void copyCorrectionPrompt()}
                                            className="inline-flex items-center gap-1.5 rounded-sm border border-[#E6E3DC] bg-white px-3 py-1.5 font-mono text-[11px] text-[#161614] transition-colors hover:border-[#161614]"
                                        >
                                            {copiedFix ? (
                                                <Check className="h-3.5 w-3.5 text-[#1E5631]" />
                                            ) : (
                                                <Copy className="h-3.5 w-3.5" />
                                            )}
                                            {copiedFix
                                                ? 'Prompt copiado'
                                                : 'Copiar prompt de corrección para tu IA'}
                                        </button>
                                    </div>
                                )}

                                <div className="space-y-2.5">
                                    {report.issues.map((iss, idx) => (
                                        <div
                                            key={`${iss.title}-${idx}`}
                                            className={
                                                iss.level === 'critical'
                                                    ? 'rounded-sm border border-[#E8C5C5] bg-[#FDF2F2] p-4'
                                                    : 'rounded-sm border border-[#EADCB8] bg-[#FEF9EC] p-4'
                                            }
                                        >
                                            <div className="flex items-start justify-between gap-3">
                                                <div className="flex items-start gap-2.5">
                                                    {iss.level === 'critical' ? (
                                                        <XCircle className="mt-0.5 h-4 w-4 shrink-0 text-[#9B2C2C]" />
                                                    ) : (
                                                        <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[#8A5A00]" />
                                                    )}
                                                    <div>
                                                        <div className="text-sm font-medium text-[#161614]">
                                                            {iss.title}
                                                        </div>
                                                        <p className="mt-1 text-xs leading-relaxed text-[#5E5C55]">
                                                            {iss.explanation}
                                                        </p>
                                                        {iss.suggestion && (
                                                            <p className="mt-1.5 font-mono text-[11px] text-[#161614]">
                                                                → {iss.suggestion}
                                                            </p>
                                                        )}
                                                    </div>
                                                </div>

                                                {iss.law_id && iss.article && (
                                                    <button
                                                        type="button"
                                                        onClick={() =>
                                                            void inspectArticle(
                                                                iss.law_id!,
                                                                iss.article!,
                                                            )
                                                        }
                                                        className="shrink-0 rounded-sm border border-[#D8D4C9] bg-white px-2.5 py-1 font-mono text-[11px] text-[#161614] hover:border-[#161614]"
                                                    >
                                                        Ver SPIJ
                                                    </button>
                                                )}
                                            </div>
                                        </div>
                                    ))}
                                </div>

                                {/* Verified live citations */}
                                {report.verified.filter((v) => v.status === 'in_force').length > 0 && (
                                    <div className="space-y-2">
                                        <h3 className="font-mono text-[11px] uppercase tracking-[0.14em] text-[#7A766D]">
                                            Citas vigentes verificadas
                                        </h3>
                                        <div className="flex flex-wrap gap-2">
                                            {report.verified
                                                .filter((v) => v.status === 'in_force')
                                                .map((v) => (
                                                    <button
                                                        key={`${v.law_id}-${v.article}`}
                                                        type="button"
                                                        onClick={() =>
                                                            void inspectArticle(v.law_id, v.article)
                                                        }
                                                        className="inline-flex items-center gap-1.5 rounded-sm border border-[#C6DFCD] bg-[#ECF4EE] px-2.5 py-1 font-mono text-xs text-[#1E5631] transition-colors hover:border-[#1E5631]"
                                                    >
                                                        <CheckCircle2 className="h-3.5 w-3.5" />
                                                        {v.law_id} art. {v.article}
                                                    </button>
                                                ))}
                                        </div>
                                    </div>
                                )}

                                {/* Article SPIJ + Lean 4 Drawer */}
                                {(loadingArt || selectedArt) && (
                                    <div className="rounded-sm border border-[#161614] bg-white p-5">
                                        {loadingArt || !selectedArt ? (
                                            <div className="font-mono text-xs text-[#7A766D]">
                                                Cargando texto oficial del SPIJ...
                                            </div>
                                        ) : (
                                            <div className="space-y-3">
                                                <div className="flex items-start justify-between gap-4 border-b border-[#E6E3DC] pb-3">
                                                    <div>
                                                        <div className="font-mono text-[11px] uppercase text-[#7A766D]">
                                                            {selectedArt.law_id} · Art. {selectedArt.article} ·{' '}
                                                            {selectedArt.status}
                                                        </div>
                                                        <h4 className="mt-1 font-serif text-xl text-[#161614]">
                                                            {selectedArt.law_title}
                                                        </h4>
                                                    </div>
                                                    {selectedArt.spij_url && (
                                                        <a
                                                            href={selectedArt.spij_url}
                                                            target="_blank"
                                                            rel="noreferrer"
                                                            className="inline-flex shrink-0 items-center gap-1 font-mono text-[11px] text-[#161614] underline"
                                                        >
                                                            SPIJ
                                                            <ExternalLink className="h-3 w-3" />
                                                        </a>
                                                    )}
                                                </div>

                                                {selectedArt.text ? (
                                                    <pre className="max-h-52 overflow-y-auto whitespace-pre-wrap rounded-sm bg-[#FAF9F6] p-3.5 font-sans text-xs leading-relaxed text-[#161614]">
                                                        {selectedArt.text}
                                                    </pre>
                                                ) : (
                                                    <p className="text-xs text-[#5E5C55]">
                                                        {selectedArt.explanation}
                                                    </p>
                                                )}

                                                {selectedArt.findings.length > 0 && (
                                                    <div className="space-y-2 border-t border-[#E5E3DF] pt-3">
                                                        <div className="text-[11px] font-medium text-[#2B3A67]">
                                                            Conflictos normativos detectados ({selectedArt.findings.length})
                                                        </div>
                                                        {selectedArt.findings.map((f) => (
                                                            <div
                                                                key={f.id}
                                                                className="rounded-sm border border-[#D4DCEB] bg-[#EEF1F7] p-3 text-xs"
                                                            >
                                                                <div className="font-medium text-[#161614]">
                                                                    {f.title}
                                                                </div>
                                                                <p className="mt-1 text-[11px] text-[#464A55]">
                                                                    {f.summary}
                                                                </p>
                                                                {f.theorems.length > 0 && (
                                                                    <div className="mt-2 flex flex-wrap gap-2">
                                                                        {f.theorems.map((t) => (
                                                                            <a
                                                                                key={t.name}
                                                                                href={t.github_url ?? '#'}
                                                                                target="_blank"
                                                                                rel="noreferrer"
                                                                                className="inline-flex items-center gap-1 font-mono text-[10px] text-[#2B3A67] underline"
                                                                            >
                                                                                {t.name}
                                                                                <ExternalLink className="h-2.5 w-2.5" />
                                                                            </a>
                                                                        ))}
                                                                    </div>
                                                                )}
                                                            </div>
                                                        ))}
                                                    </div>
                                                )}
                                            </div>
                                        )}
                                    </div>
                                )}
                            </>
                        )}
                    </div>
                </div>
            </section>
        </SiteLayout>
    );
}
