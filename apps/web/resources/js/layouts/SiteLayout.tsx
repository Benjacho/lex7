import { Link, router, usePage } from '@inertiajs/react';
import { ArrowUpRight, LogOut, Menu, X } from 'lucide-react';
import type { ReactNode } from 'react';
import { useState } from 'react';
import type { AuthUser, SnapshotMeta } from '../types/lex7';

interface SiteLayoutProps {
    children: ReactNode;
    meta?: SnapshotMeta;
    darkHeader?: boolean;
}

export function SiteLayout({ children, darkHeader = false }: SiteLayoutProps) {
    const page = usePage<{ authUser?: AuthUser | null }>();
    const url = page.url;
    const authUser = page.props.authUser ?? null;
    const [mobileOpen, setMobileOpen] = useState(false);

    const navItems = [
        { href: '/index', label: 'Índice de IA Legal' },
        { href: '/mcp', label: 'Cómo conectar' },
    ];

    const handleLogout = () => {
        setMobileOpen(false);
        router.post('/logout');
    };

    return (
        <div className="flex min-h-screen flex-col bg-[#FAFAF9] text-[#0F0E0D]">
            <header
                className={
                    darkHeader
                        ? 'sticky top-0 z-40 border-b border-white/10 bg-[#0F0E0D]/90 text-[#FAFAF9] backdrop-blur-md'
                        : 'sticky top-0 z-40 border-b border-[#E5E3DF] bg-[#FAFAF9]/90 text-[#0F0E0D] backdrop-blur-md'
                }
            >
                <div className="mx-auto flex h-16 max-w-[1280px] items-center justify-between px-6 md:px-10">
                    <Link
                        href="/"
                        className="font-serif text-[26px] leading-none tracking-[-0.03em] transition-opacity hover:opacity-75"
                    >
                        lex7
                    </Link>

                    <nav className="hidden items-center gap-8 md:flex">
                        {navItems.map((item) => {
                            const active = url.startsWith(item.href);
                            return (
                                <Link
                                    key={item.href}
                                    href={item.href}
                                    className={
                                        active
                                            ? darkHeader
                                                ? 'text-[13px] font-medium text-[#FAFAF9]'
                                                : 'text-[13px] font-medium text-[#0F0E0D]'
                                            : darkHeader
                                              ? 'text-[13px] text-white/60 transition-colors hover:text-[#FAFAF9]'
                                              : 'text-[13px] text-[#5C5952] transition-colors hover:text-[#0F0E0D]'
                                    }
                                >
                                    {item.label}
                                </Link>
                            );
                        })}
                    </nav>

                    <div className="flex items-center gap-3">
                        {authUser ? (
                            <>
                                <Link
                                    href="/dashboard"
                                    className={
                                        darkHeader
                                            ? 'inline-flex items-center gap-2 rounded bg-[#FAFAF9] px-3.5 py-2 text-xs font-medium text-[#0F0E0D] transition-colors hover:bg-white/85'
                                            : 'inline-flex items-center gap-2 rounded bg-[#0F0E0D] px-3.5 py-2 text-xs font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825]'
                                    }
                                >
                                    <span>Panel</span>
                                    <span className="hidden opacity-65 sm:inline">
                                        · {authUser.name.split(' ')[0]}
                                    </span>
                                </Link>
                                <button
                                    type="button"
                                    onClick={handleLogout}
                                    title="Cerrar sesión"
                                    className={
                                        darkHeader
                                            ? 'inline-flex h-8 w-8 items-center justify-center rounded border border-white/15 text-white/70 transition-colors hover:border-white/40 hover:text-white'
                                            : 'inline-flex h-8 w-8 items-center justify-center rounded border border-[#E5E3DF] text-[#5C5952] transition-colors hover:border-[#0F0E0D] hover:text-[#0F0E0D]'
                                    }
                                >
                                    <LogOut className="h-3.5 w-3.5" strokeWidth={1.6} />
                                </button>
                            </>
                        ) : (
                            <>
                                <Link
                                    href="/login"
                                    className={
                                        darkHeader
                                            ? 'hidden text-xs text-white/70 transition-colors hover:text-white sm:inline'
                                            : 'hidden text-xs text-[#5C5952] transition-colors hover:text-[#0F0E0D] sm:inline'
                                    }
                                >
                                    Iniciar sesión
                                </Link>
                                <Link
                                    href="/login"
                                    className={
                                        darkHeader
                                            ? 'inline-flex items-center gap-1.5 rounded bg-[#FAFAF9] px-3.5 py-2 text-xs font-medium text-[#0F0E0D] transition-colors hover:bg-white/85'
                                            : 'inline-flex items-center gap-1.5 rounded bg-[#0F0E0D] px-3.5 py-2 text-xs font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825]'
                                    }
                                >
                                    Empezar gratis
                                </Link>
                            </>
                        )}

                        <button
                            type="button"
                            onClick={() => setMobileOpen((v) => !v)}
                            aria-label="Abrir menú"
                            className={
                                darkHeader
                                    ? 'inline-flex h-8 w-8 items-center justify-center rounded border border-white/15 text-white/80 md:hidden'
                                    : 'inline-flex h-8 w-8 items-center justify-center rounded border border-[#E5E3DF] text-[#0F0E0D] md:hidden'
                            }
                        >
                            {mobileOpen ? (
                                <X className="h-4 w-4" strokeWidth={1.6} />
                            ) : (
                                <Menu className="h-4 w-4" strokeWidth={1.6} />
                            )}
                        </button>
                    </div>
                </div>

                {/* Mobile navigation */}
                {mobileOpen && (
                    <div
                        className={
                            darkHeader
                                ? 'border-t border-white/10 bg-[#0F0E0D] px-6 py-4 md:hidden'
                                : 'border-t border-[#E5E3DF] bg-[#FAFAF9] px-6 py-4 md:hidden'
                        }
                    >
                        <div className="flex flex-col gap-3">
                            {navItems.map((item) => (
                                <Link
                                    key={item.href}
                                    href={item.href}
                                    onClick={() => setMobileOpen(false)}
                                    className={
                                        darkHeader
                                            ? 'text-sm text-white/80 hover:text-white'
                                            : 'text-sm text-[#3A3834] hover:text-[#0F0E0D]'
                                    }
                                >
                                    {item.label}
                                </Link>
                            ))}
                            {!authUser && (
                                <Link
                                    href="/login"
                                    onClick={() => setMobileOpen(false)}
                                    className={
                                        darkHeader
                                            ? 'text-sm font-medium text-white'
                                            : 'text-sm font-medium text-[#0F0E0D]'
                                    }
                                >
                                    Iniciar sesión
                                </Link>
                            )}
                        </div>
                    </div>
                )}
            </header>

            <main className="flex-1">{children}</main>

            <footer className="border-t border-[#E5E3DF] bg-[#FAFAF9] text-[#5C5952]">
                <div className="mx-auto flex max-w-[1280px] flex-col items-start justify-between gap-4 px-6 py-10 text-xs md:flex-row md:items-center md:px-10">
                    <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
                        <span className="font-serif text-xl text-[#0F0E0D]">lex7</span>
                        <span className="text-[#8A867E]">
                            Textos oficiales del SPIJ (MINJUSDH) · Base abierta vía{' '}
                            <a
                                href="https://github.com/crafter-research/leyes-pe"
                                target="_blank"
                                rel="noreferrer"
                                className="underline decoration-[#D4D1CA] underline-offset-2 hover:text-[#0F0E0D]"
                            >
                                leyes-pe
                            </a>{' '}
                            · D.Leg. 822, art. 9 · No reemplaza asesoría legal.
                        </span>
                    </div>

                    <div className="flex items-center gap-6 text-[#0F0E0D]">
                        <Link href="/index" className="hover:opacity-70">
                            Índice IA
                        </Link>
                        <Link href="/mcp" className="hover:opacity-70">
                            Conectar
                        </Link>
                        <Link href={authUser ? '/dashboard' : '/login'} className="hover:opacity-70">
                            {authUser ? 'Panel' : 'Iniciar sesión'}
                        </Link>
                        <a
                            href="https://github.com/Benjacho/lex7"
                            target="_blank"
                            rel="noreferrer"
                            className="inline-flex items-center gap-1 hover:opacity-70"
                        >
                            GitHub
                            <ArrowUpRight className="h-3 w-3" strokeWidth={1.4} />
                        </a>
                    </div>
                </div>
            </footer>
        </div>
    );
}
