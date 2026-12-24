import { invoke } from "@tauri-apps/api/core";
import { useState, type FormEvent } from "react";
import { ArrowRight, Loader2, Lock, Server, User, Wifi } from "lucide-react";
import { api } from "../api";
import type { ConnectionStatus } from "../types";

interface OnboardingProps {
  initialUrl?: string | null;
  initialUsername?: string | null;
  initialError?: string | null;
  onConnected: (status: ConnectionStatus) => void;
}

export function Onboarding({
  initialUrl,
  initialUsername,
  initialError,
  onConnected,
}: OnboardingProps) {
  const [serverUrl, setServerUrl] = useState(initialUrl || "");
  const [username, setUsername] = useState(initialUsername || "");
  const [password, setPassword] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(initialError || null);

  const [servers, setServers] = useState<string[]>([]);
  const [discovering, setDiscovering] = useState(false);
  const [discoveryNote, setDiscoveryNote] = useState("");

  async function discoverServers() {
    setDiscovering(true);
    setDiscoveryNote("");
    try {
      const found = await invoke<string[]>("discover_music_servers");
      setServers(found);
      if (found.length === 1 && !serverUrl.trim()) setServerUrl(found[0]);
      if (!found.length) setDiscoveryNote("No se anunciaron servidores compatibles. Puedes ingresar la dirección manualmente.");
    } catch (error) {
      setDiscoveryNote(String(error));
    } finally {
      setDiscovering(false);
    }
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setLoading(true);
    try {
      const status = await api.connectServer(serverUrl, username, password);
      onConnected(status);
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setLoading(false);
    }
  }

  return (
    <div className="relative flex h-full w-full items-center justify-center bg-[#0B0B0F] overflow-hidden">
      {/* Subtle macOS drag strip */}
      <div
        data-tauri-drag-region
        className="absolute inset-x-0 top-0 h-11 z-10"
      />

      {/* Ambient glow */}
      <div
        className="pointer-events-none absolute -top-40 left-1/2 h-[520px] w-[720px] -translate-x-1/2 rounded-full opacity-25 blur-3xl"
        style={{
          background:
            "radial-gradient(circle, rgba(168,85,247,0.55) 0%, rgba(59,130,246,0.2) 45%, transparent 72%)",
        }}
      />

      <div className="relative z-10 w-full max-w-[400px] px-6 animate-fade-in">
        {/* Brand mark */}
        <div className="mb-8 flex flex-col items-center text-center">
          <div className="mb-4 flex h-14 w-14 items-center justify-center rounded-2xl bg-gradient-to-br from-violet-500 to-fuchsia-500 shadow-[0_12px_40px_-8px_rgba(168,85,247,0.65)]">
            <svg
              viewBox="0 0 24 24"
              className="h-7 w-7 text-white"
              fill="none"
              stroke="currentColor"
              strokeWidth="2.2"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <path d="M2 12h3l2.5-6 4 12 3-8 2 4H22" />
            </svg>
          </div>
          <h1 className="text-3xl font-semibold tracking-tight text-white">
            Pulse
          </h1>
          <p className="mt-1.5 text-sm text-white/50">
            Conecta tu servidor Navidrome / OpenSubsonic
          </p>
        </div>

        <form
          onSubmit={handleSubmit}
          className="space-y-4 rounded-2xl border border-white/[0.07] bg-[#14141B]/90 p-6 backdrop-blur-xl shadow-2xl"
        >
          <div className="space-y-2">
            <button type="button" disabled={discovering} onClick={() => void discoverServers()}
              className="flex min-h-11 w-full items-center gap-2 rounded-xl bg-white/[.06] px-3 text-left text-sm text-[rgb(var(--accent-rgb))] disabled:opacity-60">
              {discovering ? <Loader2 size={17} className="animate-spin"/> : <Wifi size={17}/>}
              {discovering ? "Buscando en tu red…" : "Buscar servidores en mi red"}
            </button>
            {servers.map(url => <button key={url} type="button" aria-pressed={url === serverUrl}
              className="block w-full rounded-lg bg-white/[.04] p-2.5 text-left text-xs aria-pressed:bg-[rgb(var(--accent-rgb)/.15)]"
              onClick={() => setServerUrl(url)}>{url}</button>)}
            {discoveryNote && <p role="status" className="text-xs text-white/55">{discoveryNote}</p>}
          </div>

          <div>
            <label className="mb-1.5 block text-xs font-medium text-white/60">
              URL del servidor
            </label>
            <div className="relative">
              <Server className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-white/35" />
              <input
                type="text"
                value={serverUrl}
                onChange={(e) => setServerUrl(e.target.value)}
                placeholder="http://localhost:4533 o https://navidrome.example.com"
                required
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0B0F] py-2.5 pl-10 pr-3.5 text-sm text-white placeholder:text-white/25 outline-none transition focus:border-violet-400/60 focus:ring-2 focus:ring-violet-500/20"
              />
            </div>
          </div>

          <div>
            <label className="mb-1.5 block text-xs font-medium text-white/60">
              Usuario
            </label>
            <div className="relative">
              <User className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-white/35" />
              <input
                type="text"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                placeholder="tu_usuario"
                autoComplete="username"
                required
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0B0F] py-2.5 pl-10 pr-3.5 text-sm text-white placeholder:text-white/25 outline-none transition focus:border-violet-400/60 focus:ring-2 focus:ring-violet-500/20"
              />
            </div>
          </div>

          <div>
            <label className="mb-1.5 block text-xs font-medium text-white/60">
              Contraseña
            </label>
            <div className="relative">
              <Lock className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-white/35" />
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="••••••••"
                autoComplete="current-password"
                required
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0B0F] py-2.5 pl-10 pr-3.5 text-sm text-white placeholder:text-white/25 outline-none transition focus:border-violet-400/60 focus:ring-2 focus:ring-violet-500/20"
              />
            </div>
          </div>

          {error && (
            <div className="rounded-xl border border-red-500/25 bg-red-500/10 px-3.5 py-2.5 text-xs text-red-300">
              {error}
            </div>
          )}

          <button
            type="submit"
            disabled={loading}
            className="mt-2 flex w-full items-center justify-center gap-2 rounded-xl bg-white py-2.5 text-sm font-semibold text-[#0B0B0F] transition hover:bg-white/90 active:scale-[0.99] disabled:opacity-60"
          >
            {loading ? (
              <>
                <Loader2 className="h-4 w-4 animate-spin" />
                Conectando…
              </>
            ) : (
              <>
                Conectar
                <ArrowRight className="h-4 w-4" />
              </>
            )}
          </button>

          <p className="pt-1 text-center text-[11px] leading-relaxed text-white/35">
            Autenticación OpenSubsonic (MD5 + salt). Tu contraseña se guarda
            de forma segura en este dispositivo (llavero del sistema en escritorio / almacenamiento privado en Android).
          </p>
        </form>
      </div>
    </div>
  );
}
