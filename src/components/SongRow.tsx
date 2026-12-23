import { Heart, ListPlus, MoreHorizontal, Pause, Play } from "lucide-react";
import type { Song } from "../types";
import { formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

interface SongRowProps {
  downloaded?: boolean;
  song: Song;
  index: number;
  isCurrent: boolean;
  isPlaying: boolean;
  onPlay: () => void;
  onToggleStar: (song: Song) => void;
  onEnqueue: (song: Song) => void;
  onOpenMenu?: (song: Song, x: number, y: number) => void;
  showArtist?: boolean;
  showCover?: boolean;
}

export function SongRow({
  downloaded,
  song,
  index,
  isCurrent,
  isPlaying,
  onPlay,
  onToggleStar,
  onEnqueue,
  onOpenMenu,
  showArtist = false,
  showCover = false,
}: SongRowProps) {
  return (
    <div
      onDoubleClick={onPlay}
      onContextMenu={(e) => {
        if (!onOpenMenu) return;
        e.preventDefault();
        onOpenMenu(song, e.clientX, e.clientY);
      }}
      className={`group grid grid-cols-[36px_minmax(0,1fr)_auto_auto_auto_54px] items-center gap-2.5 rounded-xl px-3 py-2 text-sm transition-colors ${
        isCurrent
          ? "bg-white/[0.08] text-white"
          : "text-white/80 hover:bg-white/[0.05]"
      }`}
    >
      {/* Index / Cover / Play button */}
      {showCover ? (
        <button
          onClick={onPlay}
          className="relative h-9 w-9 overflow-hidden rounded-lg bg-white/10"
          aria-label={`Reproducir ${song.title}`}
        >
          <CoverArt
            coverId={song.coverArt}
            alt={song.title}
            size={96}
            className="h-full w-full object-cover"
          />
          <span className="absolute inset-0 flex items-center justify-center bg-black/50 opacity-0 transition group-hover:opacity-100">
            {isCurrent && isPlaying ? (
              <Pause className="h-3.5 w-3.5 fill-white text-white" />
            ) : (
              <Play className="h-3.5 w-3.5 fill-white text-white" />
            )}
          </span>
        </button>
      ) : (
      <button
        onClick={onPlay}
        className="flex h-7 w-7 items-center justify-center rounded-lg text-white/45 transition hover:text-white"
        aria-label={`Reproducir ${song.title}`}
      >
        <span className="tabular-nums text-xs group-hover:hidden">
          {isCurrent && isPlaying ? (
            <span className="flex items-end gap-[2px] h-3">
              <span
                className="w-[2px] h-3 rounded-full animate-pulse"
                style={{ backgroundColor: "rgb(var(--accent-rgb))" }}
              />
              <span
                className="w-[2px] h-2 rounded-full animate-pulse"
                style={{
                  backgroundColor: "rgb(var(--accent-rgb))",
                  animationDelay: "150ms",
                }}
              />
              <span
                className="w-[2px] h-2.5 rounded-full animate-pulse"
                style={{
                  backgroundColor: "rgb(var(--accent-rgb))",
                  animationDelay: "300ms",
                }}
              />
            </span>
          ) : (
            song.track ?? index + 1
          )}
        </span>
        <span className="hidden group-hover:flex items-center justify-center text-white">
          {isCurrent && isPlaying ? (
            <Pause className="h-3.5 w-3.5 fill-current" />
          ) : (
            <Play className="h-3.5 w-3.5 fill-current ml-0.5" />
          )}
        </span>
      </button>
      )}

      {/* Title & Artist */}
      <div className="min-w-0">
        <div
          className={`truncate font-medium ${
            isCurrent ? "text-white" : "text-white/90"
          }`}
          style={isCurrent ? { color: "rgb(var(--accent-rgb))" } : undefined}
        >
          {downloaded && <span title="Descargada" className="text-emerald-400">✓ </span>}{song.title}
        </div>
        {showArtist && (
          <div className="truncate text-xs text-white/45">{song.artist}</div>
        )}
      </div>

      {/* Add to queue (kept inline on hover) */}
      <button
        onClick={(e) => {
          e.stopPropagation();
          onEnqueue(song);
        }}
        title="Añadir a la cola"
        className="opacity-0 group-hover:opacity-100 rounded-lg p-1.5 text-white/45 transition hover:bg-white/10 hover:text-white"
      >
        <ListPlus className="h-4 w-4" />
      </button>

      {/* Favorite (kept inline on hover) */}
      <button
        onClick={(e) => {
          e.stopPropagation();
          onToggleStar(song);
        }}
        title={song.starred ? "Quitar de favoritos" : "Añadir a favoritos"}
        className={`rounded-lg p-1.5 transition ${
          song.starred
            ? "text-pink-400 opacity-100"
            : "text-white/35 opacity-0 group-hover:opacity-100 hover:text-white"
        }`}
      >
        <Heart className={`h-4 w-4 ${song.starred ? "fill-current" : ""}`} />
      </button>

      {/* More (...) context menu button */}
      {onOpenMenu ? (
        <button
          onClick={(e) => {
            e.stopPropagation();
            const rect = e.currentTarget.getBoundingClientRect();
            onOpenMenu(song, rect.right - 8, rect.bottom + 4);
          }}
          title="Más opciones"
          className="opacity-0 group-hover:opacity-100 rounded-lg p-1.5 text-white/45 transition hover:bg-white/10 hover:text-white"
        >
          <MoreHorizontal className="h-4 w-4" />
        </button>
      ) : (
        <div className="w-7" />
      )}

      {/* Duration */}
      <div className="text-right text-xs tabular-nums text-white/40">
        {formatDuration(song.duration)}
      </div>
    </div>
  );
}
