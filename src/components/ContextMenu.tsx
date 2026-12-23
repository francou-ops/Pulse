import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Check, ChevronLeft, ChevronRight, ListMusic, Loader2, Plus } from "lucide-react";
import type { Playlist } from "../types";

export interface ContextMenuItem {
  id: string;
  label: string;
  icon?: React.ReactNode;
  danger?: boolean;
  disabled?: boolean;
  dividerBefore?: boolean;
  onClick?: () => void;
  submenu?: "playlist";
}

interface ContextMenuProps {
  x: number;
  y: number;
  items: ContextMenuItem[];
  playlists?: Playlist[];
  onLoadPlaylists?: () => Promise<Playlist[]>;
  onSelectPlaylist?: (playlistId: string) => Promise<void>;
  onCreatePlaylist?: (name: string) => Promise<void>;
  onClose: () => void;
}

export function ContextMenu({
  x,
  y,
  items,
  playlists: initialPlaylists = [],
  onLoadPlaylists,
  onSelectPlaylist,
  onCreatePlaylist,
  onClose,
}: ContextMenuProps) {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState({ left: x, top: y });
  const [mode, setMode] = useState<"main" | "playlist">("main");
  const [playlists, setPlaylists] = useState<Playlist[]>(initialPlaylists);
  const [loadingPls, setLoadingPls] = useState(false);
  const [newName, setNewName] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useLayoutEffect(() => {
    const el = menuRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const pad = 10;
    const maxLeft = Math.max(pad, window.innerWidth - rect.width - pad);
    const maxTop = Math.max(pad, window.innerHeight - rect.height - pad);
    setPos({
      left: Math.min(x, maxLeft),
      top: Math.min(y, maxTop),
    });
  }, [x, y, mode, playlists.length]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    const onClickOutside = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onClickOutside);
    window.addEventListener("scroll", onClose, true);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onClickOutside);
      window.removeEventListener("scroll", onClose, true);
    };
  }, [onClose]);

  async function openPlaylistPicker() {
    setMode("playlist");
    setError(null);
    if (onLoadPlaylists) {
      setLoadingPls(true);
      try {
        setPlaylists(await onLoadPlaylists());
      } catch (err) {
        setError(typeof err === "string" ? err : String(err));
      } finally {
        setLoadingPls(false);
      }
    }
  }

  async function handleAddToPlaylist(plId: string) {
    if (!onSelectPlaylist) return;
    setBusyId(plId);
    setError(null);
    try {
      await onSelectPlaylist(plId);
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setBusyId(null);
    }
  }

  async function handleCreate() {
    const trimmed = newName.trim();
    if (!trimmed || !onCreatePlaylist) return;
    setBusyId("__new__");
    setError(null);
    try {
      await onCreatePlaylist(trimmed);
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div
      ref={menuRef}
      style={{ left: pos.left, top: pos.top }}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
      className="fixed z-50 w-[232px] overflow-hidden rounded-xl border border-white/[0.11] bg-[#16161F]/95 p-1.5 shadow-[0_18px_48px_-10px_rgba(0,0,0,0.8)] backdrop-blur-2xl animate-fade-in select-none"
    >
      {mode === "main" ? (
        <div className="space-y-0.5">
          {items.map((item) => (
            <div key={item.id}>
              {item.dividerBefore && (
                <div className="my-1 border-t border-white/[0.07]" />
              )}
              <button
                type="button"
                disabled={item.disabled}
                onClick={() => {
                  if (item.submenu === "playlist") {
                    openPlaylistPicker();
                  } else if (item.onClick) {
                    item.onClick();
                    onClose();
                  }
                }}
                className={`flex w-full items-center justify-between gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12.5px] font-medium transition disabled:opacity-35 disabled:cursor-default ${
                  item.danger
                    ? "text-red-300 hover:bg-red-500/15"
                    : "text-white/85 hover:bg-white/[0.1] hover:text-white"
                }`}
              >
                <span className="flex items-center gap-2.5 min-w-0">
                  {item.icon && (
                    <span className="shrink-0 text-white/55">{item.icon}</span>
                  )}
                  <span className="truncate">{item.label}</span>
                </span>
                {item.submenu && (
                  <ChevronRight className="h-3.5 w-3.5 shrink-0 text-white/35" />
                )}
              </button>
            </div>
          ))}
        </div>
      ) : (
        <div className="space-y-1.5">
          <button
            type="button"
            onClick={() => setMode("main")}
            className="flex w-full items-center gap-1.5 rounded-lg px-2 py-1.5 text-[11.5px] font-medium text-white/55 transition hover:bg-white/[0.07] hover:text-white"
          >
            <ChevronLeft className="h-3.5 w-3.5" />
            Añadir a playlist
          </button>

          {/* Create new playlist */}
          <div className="flex items-center gap-1.5 px-1">
            <input
              type="text"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && handleCreate()}
              placeholder="Nueva playlist…"
              className="min-w-0 flex-1 rounded-lg border border-white/[0.09] bg-[#0B0B0F] px-2.5 py-1.5 text-[12px] text-white placeholder:text-white/30 outline-none focus:border-white/25"
            />
            <button
              type="button"
              disabled={!newName.trim() || busyId === "__new__"}
              onClick={handleCreate}
              className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-white text-[#0B0B0F] transition hover:bg-white/90 disabled:opacity-40"
              title="Crear y añadir"
            >
              {busyId === "__new__" ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Plus className="h-3.5 w-3.5" />
              )}
            </button>
          </div>

          <div className="my-1 border-t border-white/[0.07]" />

          <div className="max-h-[200px] overflow-y-auto space-y-0.5">
            {loadingPls ? (
              <div className="flex items-center justify-center gap-2 py-4 text-xs text-white/40">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                Cargando…
              </div>
            ) : playlists.length === 0 ? (
              <div className="py-3 text-center text-[11px] text-white/35">
                No tienes playlists aún
              </div>
            ) : (
              playlists.map((pl) => (
                <button
                  key={pl.id}
                  type="button"
                  disabled={busyId !== null}
                  onClick={() => handleAddToPlaylist(pl.id)}
                  className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] text-white/80 transition hover:bg-white/[0.1] hover:text-white disabled:opacity-50"
                >
                  <span className="flex items-center gap-2 min-w-0">
                    <ListMusic className="h-3.5 w-3.5 shrink-0 text-white/45" />
                    <span className="truncate">{pl.name}</span>
                  </span>
                  {busyId === pl.id ? (
                    <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin" />
                  ) : (
                    <Check className="h-3.5 w-3.5 shrink-0 opacity-0" />
                  )}
                </button>
              ))
            )}
          </div>

          {error && (
            <div className="rounded-lg border border-red-500/25 bg-red-500/10 px-2 py-1.5 text-[10.5px] text-red-200">
              {error}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
