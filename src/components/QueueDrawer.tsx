import { ArrowDown, ArrowUp, Trash2, X } from "lucide-react";
import type { PlaybackState } from "../types";
import { formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

interface QueueDrawerProps {
  playback: PlaybackState;
  onPlayIndex: (index: number) => void;
  onRemove: (index: number) => void;
  onMove: (from: number, to: number) => void;
  onClear: () => void;
  onClose: () => void;
}

export function QueueDrawer({
  playback,
  onPlayIndex,
  onRemove,
  onMove,
  onClear,
  onClose,
}: QueueDrawerProps) {
  return (
    <aside className="fixed right-0 top-0 bottom-[78px] z-20 flex w-[320px] flex-col border-l border-white/[0.07] bg-[#111117]/95 backdrop-blur-2xl shadow-2xl animate-fade-in">
      <div
        data-tauri-drag-region
        className="flex items-center justify-between border-b border-white/[0.06] px-4 pt-5 pb-3.5"
      >
        <div>
          <h3 className="text-sm font-semibold text-white">Cola</h3>
          <p className="text-[11px] text-white/40 tabular-nums">
            {playback.queue.length}{" "}
            {playback.queue.length === 1 ? "canción" : "canciones"}
          </p>
        </div>
        <div className="flex items-center gap-1">
          {playback.queue.length > 0 && (
            <button
              onClick={onClear}
              className="rounded-lg px-2 py-1 text-[11px] text-white/45 transition hover:bg-white/[0.08] hover:text-red-300"
            >
              Limpiar
            </button>
          )}
          <button
            onClick={onClose}
            className="rounded-lg p-1.5 text-white/45 transition hover:bg-white/[0.08] hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto p-2">
        {playback.queue.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center px-6 text-center text-xs text-white/35">
            La cola está vacía. Reproduce un álbum o añade canciones con el botón
            +.
          </div>
        ) : (
          <div className="space-y-0.5">
            {playback.queue.map((song, idx) => {
              const isCurrent = idx === playback.queueIndex;
              return (
                <div
                  key={`${song.id}-${idx}`}
                  onDoubleClick={() => onPlayIndex(idx)}
                  className={`group flex items-center gap-2.5 rounded-xl p-2 transition ${
                    isCurrent
                      ? "bg-white/[0.09]"
                      : "hover:bg-white/[0.05]"
                  }`}
                >
                  <button
                    onClick={() => onPlayIndex(idx)}
                    className="relative shrink-0"
                  >
                    <CoverArt
                      coverId={song.coverArt}
                      alt={song.title}
                      size={120}
                      rounded="rounded-md"
                      className="h-9 w-9"
                    />
                  </button>
                  <div className="min-w-0 flex-1">
                    <div
                      className="truncate text-xs font-medium text-white"
                      style={
                        isCurrent
                          ? { color: "rgb(var(--accent-rgb))" }
                          : undefined
                      }
                    >
                      {song.title}
                    </div>
                    <div className="truncate text-[11px] text-white/45">
                      {song.artist}
                    </div>
                  </div>
                  <div className="hidden group-hover:flex items-center gap-0.5">
                    {idx > 0 && (
                      <button
                        onClick={() => onMove(idx, idx - 1)}
                        className="rounded p-1 text-white/45 hover:bg-white/10 hover:text-white"
                        title="Subir"
                      >
                        <ArrowUp className="h-3 w-3" />
                      </button>
                    )}
                    {idx < playback.queue.length - 1 && (
                      <button
                        onClick={() => onMove(idx, idx + 1)}
                        className="rounded p-1 text-white/45 hover:bg-white/10 hover:text-white"
                        title="Bajar"
                      >
                        <ArrowDown className="h-3 w-3" />
                      </button>
                    )}
                    {!isCurrent && (
                      <button
                        onClick={() => onRemove(idx)}
                        className="rounded p-1 text-white/45 hover:bg-white/10 hover:text-red-300"
                        title="Quitar"
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    )}
                  </div>
                  <span className="group-hover:hidden text-[10.5px] tabular-nums text-white/35">
                    {formatDuration(song.duration)}
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </aside>
  );
}
