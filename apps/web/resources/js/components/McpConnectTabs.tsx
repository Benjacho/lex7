import { Check, Copy } from 'lucide-react';
import { useState } from 'react';

type ClientTab = 'claude' | 'cursor' | 'agy' | 'http';

interface McpConnectTabsProps {
    dark?: boolean;
}

const SNIPPETS: Record<ClientTab, { label: string; hint: string; code: string }> = {
    claude: {
        label: 'Claude Desktop',
        hint: 'claude_desktop_config.json',
        code: `{
  "mcpServers": {
    "lex7": {
      "command": "lex7-mcp",
      "args": ["serve", "--db", "/ruta/a/lex7.sqlite"]
    }
  }
}`,
    },
    cursor: {
        label: 'Cursor / HTTP',
        hint: 'Endpoint Streamable HTTP JSON-RPC',
        code: `{
  "mcpServers": {
    "lex7": {
      "url": "https://lex7.pe/api/mcp"
    }
  }
}`,
    },
    agy: {
        label: 'Antigravity',
        hint: 'CLI agy',
        code: `agy mcp add lex7 -- lex7-mcp serve --db /ruta/a/lex7.sqlite`,
    },
    http: {
        label: 'REST',
        hint: 'POST /api/v1/verify',
        code: `curl -X POST https://lex7.pe/api/v1/verify \\
  -H "Content-Type: application/json" \\
  -d '{"text":"Conforme al art. 34-A del TUO del IGV y el art. 210 del D.S. 006-2026-JUS ante el OSCE."}'`,
    },
};

export function McpConnectTabs({ dark = false }: McpConnectTabsProps) {
    const [tab, setTab] = useState<ClientTab>('claude');
    const [copied, setCopied] = useState(false);

    const active = SNIPPETS[tab];

    const copyCode = async () => {
        try {
            await navigator.clipboard.writeText(active.code);
            setCopied(true);
            setTimeout(() => setCopied(false), 1800);
        } catch {
            // Clipboard unavailable in insecure context
        }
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
                    {(Object.keys(SNIPPETS) as ClientTab[]).map((k) => {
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
                                {SNIPPETS[k].label}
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
