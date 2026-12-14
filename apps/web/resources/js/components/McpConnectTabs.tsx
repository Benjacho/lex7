import { ArrowUpRight, Check, Copy } from 'lucide-react';
import { useState } from 'react';

type ClientTab = 'claude' | 'chatgpt';

interface McpConnectTabsProps {
    dark?: boolean;
    mcpUrl?: string;
}

function buildSnippets(mcpUrl: string): Record<ClientTab, { label: string; hint: string; code: string }> {
    return {
        claude: {
            label: 'Claude (web y desktop)',
            hint: 'Copiamos tu URL y abrimos Conectores en Claude: haz clic en "+" → "Add custom connector", pega la URL y queda sincronizado en Claude web y Claude Desktop:',
            code: mcpUrl,
        },
        chatgpt: {
            label: 'ChatGPT',
            hint: 'Copiamos tu URL y abrimos Ajustes → Conectores en ChatGPT para pegarla en "Nuevo servidor":',
            code: mcpUrl,
        },
    };
}

export function McpConnectTabs({
    dark = false,
    mcpUrl = 'https://lex7-production-steblp.laravel.cloud/api/mcp',
}: McpConnectTabsProps) {
    const [tab, setTab] = useState<ClientTab>('claude');
    const [copied, setCopied] = useState(false);
    const [copiedClaude, setCopiedClaude] = useState(false);
    const [copiedChatGpt, setCopiedChatGpt] = useState(false);

    const snippets = buildSnippets(mcpUrl);
    const active = snippets[tab];

    const copyCode = async () => {
        try {
            await navigator.clipboard.writeText(active.code);
            setCopied(true);
            setTimeout(() => setCopied(false), 1800);
        } catch {
            // Clipboard unavailable in insecure context
        }
    };

    const handleOpenClaude = async () => {
        try {
            await navigator.clipboard.writeText(mcpUrl);
            setCopiedClaude(true);
            setTimeout(() => setCopiedClaude(false), 2500);
        } catch {
            // Clipboard unavailable
        }
        window.open('https://claude.ai/settings/connectors', '_blank', 'noopener,noreferrer');
    };

    const handleOpenChatGpt = async () => {
        try {
            await navigator.clipboard.writeText(mcpUrl);
            setCopiedChatGpt(true);
            setTimeout(() => setCopiedChatGpt(false), 2500);
        } catch {
            // Clipboard unavailable
        }
        window.open('https://chatgpt.com/#settings/Connectors', '_blank', 'noopener,noreferrer');
    };

    return (
        <div
            className={
                dark
                    ? 'overflow-hidden rounded-sm border border-[#2A2926] bg-[#191917]'
                    : 'overflow-hidden rounded-sm border border-[#E6E3DC] bg-white'
            }
        >
            <div
                className={
                    dark
                        ? 'flex flex-wrap items-center justify-between gap-2 border-b border-[#2A2926] px-4 py-2.5'
                        : 'flex flex-wrap items-center justify-between gap-2 border-b border-[#E6E3DC] bg-[#F3F1EC]/60 px-4 py-2.5'
                }
            >
                <div className="flex flex-wrap gap-1">
                    {(Object.keys(snippets) as ClientTab[]).map((k) => {
                        const isActive = tab === k;
                        return (
                            <button
                                key={k}
                                type="button"
                                onClick={() => setTab(k)}
                                className={
                                    isActive
                                        ? dark
                                            ? 'rounded-sm bg-[#FAF9F6] px-3 py-1.5 text-xs font-medium text-[#111110]'
                                            : 'rounded-sm bg-[#161614] px-3 py-1.5 text-xs font-medium text-[#FAF9F6]'
                                        : dark
                                          ? 'rounded-sm px-3 py-1.5 text-xs text-[#A39F95] transition-colors hover:text-[#FAF9F6]'
                                          : 'rounded-sm px-3 py-1.5 text-xs text-[#5E5C55] transition-colors hover:text-[#161614]'
                                }
                            >
                                {snippets[k].label}
                            </button>
                        );
                    })}
                </div>

                <button
                    type="button"
                    onClick={copyCode}
                    className={
                        dark
                            ? 'inline-flex items-center gap-1.5 rounded-sm border border-[#353430] px-2.5 py-1 font-mono text-[11px] text-[#D8D4C9] transition-colors hover:border-[#FAF9F6]'
                            : 'inline-flex items-center gap-1.5 rounded-sm border border-[#D8D4C9] bg-white px-2.5 py-1 font-mono text-[11px] text-[#161614] transition-colors hover:border-[#161614]'
                    }
                >
                    {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                    {copied ? 'Copiado' : 'Copiar'}
                </button>
            </div>

            <div className="p-5">
                <p
                    className={
                        dark
                            ? 'mb-3 text-xs text-[#A39F95]'
                            : 'mb-3 text-xs text-[#5E5C55]'
                    }
                >
                    {active.hint}
                </p>
                <div className="mb-3 flex flex-wrap gap-2">
                    {tab === 'claude' ? (
                        <button
                            type="button"
                            onClick={handleOpenClaude}
                            className={
                                dark
                                    ? 'inline-flex items-center gap-1.5 rounded bg-[#FAFAF9] px-3.5 py-2 text-xs font-medium text-[#0F0E0D] hover:bg-white/85'
                                    : 'inline-flex items-center gap-1.5 rounded bg-[#0F0E0D] px-3.5 py-2 text-xs font-medium text-[#FAFAF9] hover:bg-[#2A2825]'
                            }
                        >
                            <span>
                                {copiedClaude
                                    ? 'URL copiada · pega en Add custom connector'
                                    : 'Conectar en Claude'}
                            </span>
                            <ArrowUpRight className="h-3.5 w-3.5" strokeWidth={1.6} />
                        </button>
                    ) : (
                        <button
                            type="button"
                            onClick={handleOpenChatGpt}
                            className={
                                dark
                                    ? 'inline-flex items-center gap-1.5 rounded bg-[#FAFAF9] px-3.5 py-2 text-xs font-medium text-[#0F0E0D] hover:bg-white/85'
                                    : 'inline-flex items-center gap-1.5 rounded bg-[#0F0E0D] px-3.5 py-2 text-xs font-medium text-[#FAFAF9] hover:bg-[#2A2825]'
                            }
                        >
                            <span>
                                {copiedChatGpt
                                    ? 'URL copiada · pega en ChatGPT'
                                    : 'Abrir ChatGPT (copiar URL)'}
                            </span>
                            <ArrowUpRight className="h-3.5 w-3.5" strokeWidth={1.6} />
                        </button>
                    )}
                </div>
                <pre
                    className={
                        dark
                            ? 'overflow-x-auto rounded-sm bg-[#111110] p-4 font-mono text-xs leading-relaxed text-[#E7E3D9]'
                            : 'overflow-x-auto rounded-sm bg-[#161614] p-4 font-mono text-xs leading-relaxed text-[#F3F1EC]'
                    }
                >
                    <code>{active.code}</code>
                </pre>
            </div>
        </div>
    );
}
