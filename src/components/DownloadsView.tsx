import { useEffect, useState } from "react";
import { Download, HardDrive, Play, Trash2, Radio } from "lucide-react";
import { api } from "../api";
import type { DownloadedTrack, Song, StreamingQuality } from "../types";
import { CoverArt } from "./CoverArt";

const QUALITY_OPTIONS: { value: StreamingQuality; label: string; desc: string }[] = [
  { value: "original", label: "Original (FLAC)", desc: "Sin pérdida · mayor espacio" },
  { value: "mp3_320", label: "MP3 320", desc: "Alta calidad · recomendado" },
  { value: "mp3_192", label: "MP3 192", desc: "Equilibrado · menos espacio" },
  { value: "opus_160", label: "MP3 128", desc: "Ahorro máximo · universal" },
];

function formatBytes(bytes: number): string {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

interface DownloadsViewProps {
  downloadQuality: StreamingQuality;
  preferOffline: boolean;
  onChangeDownloadQuality: (q: StreamingQuality) => void;
  onTogglePreferOffline: (prefer: boolean) => void;
  onPlayQueue: (songs: Song[], startIndex: number) => void;
  onStreamFlacFromServer: (song: Song) => void;
}

export function DownloadsView({
  downloadQuality,
  preferOffline,
  onChangeDownloadQuality,
  onTogglePreferOffline,
  onPlayQueue,
  onStreamFlacFromServer,
}: DownloadsViewProps) {
  const [tracks, setTracks] = useState<DownloadedTrack[]>([]);
  const [loading, setLoading] = useState(true);

  async function refresh() {
    try {
      const list = await api.listDownloads();
      setTracks(list);
    } catch {
      // ignore
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    refresh();
    window.addEventListener("downloads-changed", refresh);
    return () => window.removeEventListener("downloads-changed", refresh);
  }, []);

  const [deleteError, setDeleteError] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const totalBytes = tracks.reduce((acc, t) => acc + t.sizeBytes, 0);

  async function handleDelete(songId: string) {
    setDeleteError("");
    setDeleting(true);
    try {
      await api.deleteDownload(songId);
      window.dispatchEvent(new Event("downloads-changed"));
    } catch (error) {
      setDeleteError(String(error));
    } finally {
      setDeleting(false);
    }
  }

  async function handleClearAll() {
    setDeleteError("");
    setDeleting(true);
    try {
      await api.clearDownloads();
      setConfirmClear(false);
      window.dispatchEvent(new Event("downloads-changed"));
    } catch (error) {
      setDeleteError(String(error));
    } finally {
      setDeleting(false);
    }
  }

  return (
    <div className="space-y-6 pb-8">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-white flex items-center gap-2.5">
            <Download className="h-6 w-6 text-rose-400" />
            Descargas
          </h1>

        </div>
        {tracks.length > 0 && (
          <button
            onClick={() => setConfirmClear(true)}
            className="flex items-center gap-2 rounded-xl border border-white/10 bg-white/5 px-3.5 py-2 text-xs font-medium text-white/75 transition hover:bg-rose-500/20 hover:text-rose-200"
          >
            <Trash2 className="h-3.5 w-3.5" />
            Vaciar descargas
          </button>
        )}
      </div>

      <div className="grid grid-cols-2 gap-3">
        <div className="rounded-2xl bg-white/[0.06] p-4">
          <div className="text-xl font-semibold tabular-nums">{tracks.length}</div>
          <div className="text-xs text-white/55">Canciones descargadas</div>
        </div>
        <div className="rounded-2xl bg-white/[0.06] p-4">
          <div className="text-xl font-semibold tabular-nums">{formatBytes(totalBytes)}</div>
          <div className="text-xs text-white/55">Espacio utilizado</div>
        </div>
      </div>
      {confirmClear && (
        <div className="rounded-2xl bg-white/[0.06] p-4">
          <p className="text-sm">¿Quitar las {tracks.length} copias de este dispositivo?</p>
          <div className="mt-3 flex justify-end gap-3 text-sm">
            <button type="button" disabled={deleting} onClick={() => setConfirmClear(false)}>Cancelar</button>
            <button type="button" disabled={deleting} onClick={handleClearAll}
              className="rounded-full bg-rose-500/20 px-4 py-2 text-rose-200">Vaciar</button>
          </div>
        </div>
      )}
      {deleteError && <p role="alert" className="text-sm text-rose-300">{deleteError}</p>}

      {/* Symfonium-style quality & offline preference panel */}
      <div className="rounded-2xl border border-white/10 bg-white/[0.04] p-4 space-y-4">
        <div>
          <div className="text-xs font-semibold uppercase tracking-wider text-white/50 mb-2">
            Calidad por defecto para descargas
          </div>
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
            {QUALITY_OPTIONS.map((opt) => {
              const active = downloadQuality === opt.value;
              return (
                <button
                  key={opt.value}
                  onClick={() => onChangeDownloadQuality(opt.value)}
                  className={`rounded-xl border px-3 py-2.5 text-left transition ${
                    active
                      ? "border-rose-400/60 bg-rose-500/15 text-white"
                      : "border-white/10 bg-white/[0.03] text-white/65 hover:bg-white/[0.08]"
                  }`}
                >
                  <div className="text-sm font-semibold">{opt.label}</div>
                  <div className="text-[11px] text-white/45 mt-0.5">{opt.desc}</div>
                </button>
              );
            })}
          </div>
        </div>

        <label className="flex items-center justify-between gap-3 cursor-pointer pt-2 border-t border-white/10">
          <div>
            <div className="text-sm font-medium text-white/90">Preferir copia descargada</div>
            <div className="text-xs text-white/45">
              Si está descargada, se reproduce localmente. Siempre puedes cambiar a FLAC del servidor desde el reproductor.
            </div>
          </div>
          <input
            type="checkbox"
            checked={preferOffline}
            onChange={(e) => onTogglePreferOffline(e.target.checked)}
            className="h-4 w-4 accent-rose-500"
          />
        </label>
      </div>

      {/* List */}
      {loading ? (
        <div className="py-12 text-center text-sm text-white/45">Cargando descargas…</div>
      ) : tracks.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-white/10 bg-white/[0.02] py-14 text-center">
          <HardDrive className="mx-auto h-9 w-9 text-white/25 mb-3" />
          <p className="text-sm font-medium text-white/70">Aún no tienes canciones descargadas</p>
          <p className="text-xs text-white/45 mt-1">
            Usa el menú de 3 puntos (⋮) en cualquier canción o álbum para guardarlo offline.
          </p>
        </div>
      ) : (
        <div className="space-y-1.5">
          {tracks.map((item, idx) => (
            <div
              key={item.song.id}
              className="group flex items-center gap-3 rounded-xl px-3 py-2.5 transition hover:bg-white/[0.06]"
            >
              <button
                onClick={() =>
                  onPlayQueue(
                    tracks.map((t) => t.song),
                    idx
                  )
                }
                className="relative h-11 w-11 shrink-0 overflow-hidden rounded-lg bg-white/10"
              >
                <CoverArt coverId={item.song.coverArt} alt={item.song.title} size={96} className="h-full w-full object-cover" />
                <span className="absolute inset-0 flex items-center justify-center bg-black/50 opacity-0 transition group-hover:opacity-100">
                  <Play className="h-4 w-4 fill-white text-white" />
                </span>
              </button>

              <div className="min-w-0 flex-1">
                <div className="truncate text-sm font-medium text-white">{item.song.title}</div>
                <div className="truncate text-xs text-white/50">
                  {item.song.artist} · {item.song.album}
                </div>
              </div>

              <span className="hidden sm:inline-flex rounded-full bg-white/10 px-2.5 py-0.5 text-[11px] font-medium text-white/75">
                {item.qualityLabel}
              </span>
              <span className="hidden md:inline text-xs text-white/40 tabular-nums w-16 text-right">
                {formatBytes(item.sizeBytes)}
              </span>

              {item.quality !== "original" && (
                <button
                  title="Reproducir FLAC desde el servidor"
                  onClick={() => onStreamFlacFromServer(item.song)}
                  className="rounded-lg border border-white/10 bg-white/5 px-2.5 py-1.5 text-[11px] font-medium text-white/75 transition hover:bg-white/15 hover:text-white flex items-center gap-1"
                >
                  <Radio className="h-3 w-3" />
                  FLAC
                </button>
              )}

              <button
                title="Borrar descarga offline"
                disabled={deleting}
                onClick={() => handleDelete(item.song.id)}
                className="rounded-lg p-1.5 text-white/45 transition hover:bg-rose-500/20 hover:text-rose-300"
              >
                <Trash2 className="h-4 w-4" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
