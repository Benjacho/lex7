import { Form, Head, Link, usePage } from '@inertiajs/react';
import { ArrowRight, ShieldCheck } from 'lucide-react';
import { SiteLayout } from '../layouts/SiteLayout';

interface LoginProps {
    workosConfigured: boolean;
    devLoginEnabled: boolean;
}

export default function Login({ workosConfigured, devLoginEnabled }: LoginProps) {
    const page = usePage<{ status?: string | null }>();
    const status = page.props.status ?? null;

    return (
        <SiteLayout>
            <Head title="Iniciar sesión — lex7" />

            <section className="mx-auto flex max-w-[1280px] items-center justify-center px-6 py-20 md:px-10 md:py-28">
                <div className="w-full max-w-[440px]">
                    <p className="font-mono text-[11px] uppercase tracking-[0.14em] text-[#7A766E]">
                        Acceso a estudios y equipos legales
                    </p>
                    <h1 className="mt-3 font-serif text-[40px] leading-[1.06] tracking-[-0.025em] text-[#0F0E0D]">
                        Conecta tu estudio a lex7.
                    </h1>
                    <p className="mt-3 text-sm leading-relaxed text-[#5C5952]">
                        Un solo acceso para tus organizaciones, llaves de equipo y conexión directa
                        con Claude y ChatGPT.
                    </p>

                    {status && (
                        <div className="mt-6 rounded border border-[#D9D6CE] bg-[#F2F1F0] px-4 py-3 text-xs text-[#2E2C29]">
                            {status}
                        </div>
                    )}

                    <div className="mt-8 rounded border border-[#E5E3DF] bg-white p-6">
                        <a
                            href="/auth/workos"
                            className="flex w-full items-center justify-center gap-2.5 rounded bg-[#0F0E0D] px-4 py-3 text-sm font-medium text-[#FAFAF9] transition-colors hover:bg-[#2A2825]"
                        >
                            <span>Continuar con Google o SSO</span>
                            <ArrowRight className="h-4 w-4" strokeWidth={1.6} />
                        </a>

                        <p className="mt-3 text-center text-[11px] text-[#7A766E]">
                            {workosConfigured
                                ? 'Autenticación gestionada vía WorkOS AuthKit · OAuth 2.1 + SSO.'
                                : 'WorkOS AuthKit listo para producción (pendiente configurar llaves en .env).'}
                        </p>

                        {devLoginEnabled && (
                            <div className="mt-6 border-t border-[#E5E3DF] pt-6">
                                <div className="mb-4 flex items-center justify-between">
                                    <span className="font-mono text-[10px] uppercase tracking-[0.12em] text-[#7A766E]">
                                        Acceso local de pruebas
                                    </span>
                                    <span className="rounded bg-[#F2F1F0] px-2 py-0.5 font-mono text-[10px] text-[#5C5952]">
                                        APP_ENV=local
                                    </span>
                                </div>

                                <Form action="/auth/dev-login" method="post" className="space-y-4">
                                    {({ errors, processing }) => (
                                        <>
                                            <div>
                                                <label
                                                    htmlFor="name"
                                                    className="block text-xs font-medium text-[#2E2C29]"
                                                >
                                                    Nombre completo
                                                </label>
                                                <input
                                                    id="name"
                                                    name="name"
                                                    type="text"
                                                    required
                                                    defaultValue="Estudio Pérez & Asociados"
                                                    className="mt-1.5 w-full rounded border border-[#D8D4CA] bg-[#FAFAF9] px-3 py-2 text-sm text-[#0F0E0D] outline-none transition-colors focus:border-[#0F0E0D] focus:bg-white"
                                                />
                                                {errors.name && (
                                                    <p className="mt-1 text-xs text-[#991B1B]">
                                                        {errors.name}
                                                    </p>
                                                )}
                                            </div>

                                            <div>
                                                <label
                                                    htmlFor="email"
                                                    className="block text-xs font-medium text-[#2E2C29]"
                                                >
                                                    Correo profesional
                                                </label>
                                                <input
                                                    id="email"
                                                    name="email"
                                                    type="email"
                                                    required
                                                    defaultValue="socio@estudio.pe"
                                                    className="mt-1.5 w-full rounded border border-[#D8D4CA] bg-[#FAFAF9] px-3 py-2 text-sm text-[#0F0E0D] outline-none transition-colors focus:border-[#0F0E0D] focus:bg-white"
                                                />
                                                {errors.email && (
                                                    <p className="mt-1 text-xs text-[#991B1B]">
                                                        {errors.email}
                                                    </p>
                                                )}
                                            </div>

                                            <button
                                                type="submit"
                                                disabled={processing}
                                                className="w-full rounded border border-[#0F0E0D] bg-white px-4 py-2.5 text-xs font-medium text-[#0F0E0D] transition-colors hover:bg-[#F2F1F0] disabled:opacity-50"
                                            >
                                                {processing
                                                    ? 'Ingresando...'
                                                    : 'Entrar en modo local'}
                                            </button>
                                        </>
                                    )}
                                </Form>
                            </div>
                        )}
                    </div>

                    <div className="mt-6 flex items-center justify-between text-xs text-[#7A766E]">
                        <span className="inline-flex items-center gap-1.5">
                            <ShieldCheck className="h-3.5 w-3.5" strokeWidth={1.6} />
                            Tus borradores no salen de tu cuenta
                        </span>
                        <Link href="/mcp" className="text-[#0F0E0D] underline underline-offset-2">
                            Ver guía MCP
                        </Link>
                    </div>
                </div>
            </section>
        </SiteLayout>
    );
}
