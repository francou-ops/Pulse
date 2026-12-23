import { useEffect, useState } from "react";
import { HardDrive, LogOut, Trash2, X } from "lucide-react";
import { api } from "../api";
import type { AppConfig, CacheStats, StreamingQuality } from "../types";
import { formatBytes } from "../utils";

interface SettingsModalProps {
  config: AppConfig;
  onConfigUpdated: (cfg: AppConfig) => void;
  onLogout: () => void;
  onClose: () => void;
}

const QUALITY_OPTIONS: {
  value: StreamingQuality;
  label: string;
  desc: string;
}[] = [
  { value: "original", label: "Original", desc: "FLAC / sin transcodificar" },
  { value: "mp3_320", label: "MP3 320", desc: "Alta calidad" },
  { value: "mp3_192", label: "MP3 192", desc: "Equilibrado (Tailscale)" },
  { value: "opus_160", label: "Opus 160", desc: "Eficiente y nítido" },
];

export function SettingsModal({
  config,
  onConfigUpdated,
  onLogout,
  onClose,
}: SettingsModalProps) {
  const [quality, setQuality] = useState<StreamingQuality>(
    config.streamingQuality
  );
  const [lrclib, setLrclib] = useState(config.lrclibEnabled);
  const [scrobble, setScrobble] = useState(config.scrobbleEnabled);
  const [stats, setStats] = useState<CacheStats | null>(null);
  const [saving, setSaving] = useState(false);
  const [clearing, setClearing] = useState(false);

  useEffect(() => {
    api.getCacheStats().then(setStats).catch(() => {});
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  async function save(
    nextQ = quality,
    nextLrc = lrclib,
    nextScrob = scrobble
  ) {
    setSaving(true);
    try {
      const updated = await api.updateSettings(nextQ, nextLrc, nextScrob);
      onConfigUpdated(updated);
    } finally {
      setSaving(false);
    }
  }

  async function handleClearCache() {
    setClearing(true);
    try {
      await api.clearCache();
      const s = await api.getCacheStats();
      setStats(s);
    } finally {
      setClearing(false);
    }
  }

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm animate-fade-in"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-[460px] rounded-2xl border border-white/10 bg-[#14141B] shadow-2xl overflow-hidden"
      >
        <div className="flex items-center justify-between border-b border-white/[0.06] px-5 py-4">
          <h2 className="text-base font-semibold text-white">Ajustes</h2>
          <button
            onClick={onClose}
            className="rounded-lg p-1.5 text-white/45 transition hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-5 p-5">
          {/* Streaming Quality */}
          <div>
            <div className="mb-2 text-xs font-semibold uppercase tracking-wider text-white/40">
              Calidad de streaming
            </div>
            <div className="grid grid-cols-2 gap-2">
              {QUALITY_OPTIONS.map((opt) => {
                const active = quality === opt.value;
                return (
                  <button
                    key={opt.value}
                    disabled={saving}
                    onClick={() => {
                      setQuality(opt.value);
                      save(opt.value, lrclib, scrobble);
                    }}
                    className={`rounded-xl border px-3 py-2.5 text-left transition ${
                      active
                        ? "border-white/30 bg-white/[0.11] text-white"
                        : "border-white/[0.06] bg-white/[0.03] text-white/70 hover:bg-white/[0.07]"
                    }`}
                  >
                    <div className="text-xs font-semibold">{opt.label}</div>
                    <div className="text-[10.5px] text-white/40">{opt.desc}</div>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Toggles */}
          <div className="space-y-2.5 border-t border-white/[0.06] pt-4">
            <label className="flex cursor-pointer items-center justify-between rounded-xl px-1 py-1">
              <div>
                <div className="text-sm font-medium text-white/90">
                  Fallback a lrclib.net
                </div>
                <div className="text-[11px] text-white/40">
                  Busca letras sincronizadas si faltan en Navidrome
                </div>
              </div>
              <input
                type="checkbox"
                checked={lrclib}
                onChange={(e) => {
                  setLrclib(e.target.checked);
                  save(quality, e.target.checked, scrobble);
                }}
                className="h-4 w-4 accent-violet-500"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between rounded-xl px-1 py-1">
              <div>
                <div className="text-sm font-medium text-white/90">
                  Scrobbling
                </div>
                <div className="text-[11px] text-white/40">
                  Reporta reproducciones a Navidrome
                </div>
              </div>
              <input
                type="checkbox"
                checked={scrobble}
                onChange={(e) => {
                  setScrobble(e.target.checked);
                  save(quality, lrclib, e.target.checked);
                }}
                className="h-4 w-4 accent-violet-500"
              />
            </label>
          </div>

          {/* Cache */}
          <div className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-white/[0.03] px-3.5 py-3">
            <div className="flex items-center gap-2.5">
              <HardDrive className="h-4 w-4 text-white/45" />
              <div>
                <div className="text-xs font-medium text-white/90">
                  Caché local (portadas + letras)
                </div>
                <div className="text-[11px] text-white/40 tabular-nums">
                  {stats
                    ? `${formatBytes(stats.totalBytes)} · ${stats.coverCount} portadas · ${stats.lyricsCount} letras`
                    : "Calculando…"}
                </div>
              </div>
            </div>
            <button
              onClick={handleClearCache}
              disabled={clearing}
              className="flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.05] px-2.5 py-1.5 text-[11px] text-white/75 transition hover:bg-white/[0.12] hover:text-white disabled:opacity-40"
            >
              <Trash2 className="h-3.5 w-3.5" />
              Limpiar
            </button>
          </div>

          {/* Server info + Logout */}
          <div className="flex items-center justify-between border-t border-white/[0.06] pt-4">
            <div className="min-w-0 pr-3">
              <div className="truncate text-xs font-medium text-white/70">
                {config.username}
              </div>
              <div className="truncate text-[11px] text-white/35">
                {config.serverUrl}
              </div>
            </div>
            <button
              onClick={onLogout}
              className="flex shrink-0 items-center gap-1.5 rounded-xl border border-red-500/25 bg-red-500/10 px-3 py-1.5 text-xs font-medium text-red-300 transition hover:bg-red-500/20"
            >
              <LogOut className="h-3.5 w-3.5" />
              Cerrar sesión
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
