import { useEffect, useMemo, useState, type FormEvent } from "react";
import { AlertCircle, FolderMinus, Loader2, Lock, Trash2, X } from "lucide-react";
import { api } from "../api";
import type { Album, ServerLibraryArtist, ServerLibraryItem } from "../types";

interface DeleteServerModalProps {
  album: Album;
  onDeleted: (message: string) => void;
  onClose: () => void;
}

interface FlatLibraryEntry {
  artist: string;
  item: ServerLibraryItem;
  matches: boolean;
}

export function DeleteServerModal({
  album,
  onDeleted,
  onClose,
}: DeleteServerModalProps) {
  const [library, setLibrary] = useState<ServerLibraryArtist[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [pin, setPin] = useState("");
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    api
      .musicReqLibrary()
      .then((data) => {
        if (!active) return;
        setLibrary(data);
        setLoadError(null);
      })
      .catch((err) => {
        if (!active) return;
        setLoadError(typeof err === "string" ? err : String(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      active = false;
      window.removeEventListener("keydown", onKey);
    };
  }, [onClose]);

  const entries = useMemo<FlatLibraryEntry[]>(() => {
    const artistNorm = album.artist.trim().toLowerCase();
    const albumNorm = album.name.trim().toLowerCase();
    const list: FlatLibraryEntry[] = [];
    for (const group of library) {
      const gArtist = group.artist.trim().toLowerCase();
      for (const item of group.items) {
        const iName = item.name.trim().toLowerCase();
        const matches =
          (gArtist.includes(artistNorm) || artistNorm.includes(gArtist)) &&
          (iName.includes(albumNorm) || albumNorm.includes(iName));
        list.push({ artist: group.artist, item, matches });
      }
    }
    list.sort((a, b) => Number(b.matches) - Number(a.matches));
    return list;
  }, [library, album.artist, album.name]);

  // Preselect first strong match automatically
  useEffect(() => {
    if (selectedPath !== null || entries.length === 0) return;
    const exact = entries.find((e) => e.matches);
    if (exact) setSelectedPath(exact.item.path);
  }, [entries, selectedPath]);

  const matchedCount = entries.filter((e) => e.matches).length;

  async function handleConfirmDelete(e: FormEvent) {
    e.preventDefault();
    if (!selectedPath || !pin.trim()) return;
    setDeleting(true);
    setDeleteError(null);
    try {
      await api.musicReqDeleteLibrary(pin.trim(), selectedPath);
      setPin("");
      onDeleted(`"${album.name}" eliminado del servidor`);
      onClose();
    } catch (err) {
      const msg = typeof err === "string" ? err : String(err);
      setDeleteError(msg);
    } finally {
      setDeleting(false);
    }
  }

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm animate-fade-in"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-[470px] overflow-hidden rounded-2xl border border-white/10 bg-[#14141B] shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-white/[0.06] px-5 py-4">
          <div className="flex items-center gap-2 text-sm font-semibold text-red-300">
            <Trash2 className="h-4 w-4" />
            Borrar del servidor
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-white/45 transition hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form onSubmit={handleConfirmDelete} className="space-y-4 p-5">
          <div className="text-xs text-white/60 leading-relaxed">
            Selecciona la carpeta en el servidor que deseas eliminar para{" "}
            <span className="font-semibold text-white">{album.name}</span>{" "}
            <span className="text-white/40">({album.artist})</span>. Esta acción
            es permanente y se pedirá tu PIN cada vez (nunca se guarda).
          </div>

          {loading ? (
            <div className="flex items-center justify-center gap-2 py-8 text-xs text-white/45">
              <Loader2 className="h-4 w-4 animate-spin" />
              Consultando biblioteca del servidor…
            </div>
          ) : loadError ? (
            <div className="flex items-center gap-2 rounded-xl border border-red-500/25 bg-red-500/10 px-3.5 py-2.5 text-xs text-red-200">
              <AlertCircle className="h-4 w-4 shrink-0" />
              <span>{loadError}</span>
            </div>
          ) : entries.length === 0 ? (
            <div className="rounded-xl border border-white/[0.06] bg-white/[0.02] p-5 text-center text-xs text-white/40">
              La biblioteca gestionada por music-req está vacía.
            </div>
          ) : (
            <div className="space-y-1.5">
              {matchedCount === 0 && (
                <div className="text-[11px] text-amber-300/90 px-1">
                  No hubo coincidencia exacta; elige manualmente la carpeta a borrar:
                </div>
              )}
              <div className="max-h-[190px] overflow-y-auto space-y-1 rounded-xl border border-white/[0.06] bg-[#0B0B0F]/60 p-1.5">
                {entries.map((entry) => {
                  const selected = selectedPath === entry.item.path;
                  return (
                    <button
                      type="button"
                      key={entry.item.path}
                      onClick={() => setSelectedPath(entry.item.path)}
                      className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition ${
                        selected
                          ? "bg-red-500/20 text-white ring-1 ring-red-400/40"
                          : "text-white/75 hover:bg-white/[0.06]"
                      }`}
                    >
                      <FolderMinus className="h-4 w-4 shrink-0 text-white/45" />
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-xs font-medium">
                          {entry.item.name}
                          {entry.matches && (
                            <span className="ml-1.5 rounded bg-emerald-500/20 px-1.5 py-0.5 text-[9.5px] font-semibold text-emerald-300">
                              coincide
                            </span>
                          )}
                        </div>
                        <div className="truncate text-[10.5px] text-white/40">
                          {entry.artist} · {entry.item.trackCount}{" "}
                          {entry.item.trackCount === 1 ? "pista" : "pistas"}
                        </div>
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {/* PIN Input (never stored in disk or keyring) */}
          <div>
            <label className="mb-1.5 block text-xs font-medium text-white/60">
              PIN de confirmación
            </label>
            <div className="relative">
              <Lock className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-white/35" />
              <input
                type="password"
                value={pin}
                onChange={(e) => setPin(e.target.value)}
                placeholder="Ingresa tu PIN…"
                autoComplete="off"
                required
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0B0F] py-2 pl-9 pr-3 text-sm text-white placeholder:text-white/25 outline-none focus:border-red-400/50 focus:ring-2 focus:ring-red-500/20"
              />
            </div>
          </div>

          {deleteError && (
            <div className="flex items-center gap-2 rounded-xl border border-red-500/30 bg-red-500/15 px-3.5 py-2 text-xs font-medium text-red-200">
              <AlertCircle className="h-4 w-4 shrink-0" />
              <span>{deleteError}</span>
            </div>
          )}

          <div className="flex items-center justify-end gap-2 pt-1">
            <button
              type="button"
              onClick={onClose}
              className="rounded-xl border border-white/[0.08] bg-white/[0.05] px-4 py-2 text-xs font-medium text-white/75 transition hover:bg-white/[0.1]"
            >
              Cancelar
            </button>
            <button
              type="submit"
              disabled={!selectedPath || !pin.trim() || deleting}
              className="flex items-center gap-1.5 rounded-xl bg-red-500 px-4 py-2 text-xs font-semibold text-white transition hover:bg-red-400 disabled:opacity-40"
            >
              {deleting ? (
                <>
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  Borrando…
                </>
              ) : (
                <>
                  <Trash2 className="h-3.5 w-3.5" />
                  Eliminar
                </>
              )}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
