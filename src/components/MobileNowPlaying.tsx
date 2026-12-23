import { useState } from "react";
import {
  ChevronDown,
  Download,
  Heart,
  Loader2,
  Mic2,
  MonitorSpeaker,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
} from "lucide-react";
import type { PlaybackState, RepeatMode, Song, StreamingQuality } from "../types";
import { formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

const QUALITY_OPTIONS: { value: StreamingQuality; label: string; desc: string }[] = [
  { value: "original", label: "Original", desc: "FLAC / sin transcodificar" },
  { value: "mp3_320", label: "MP3 320", desc: "Alta calidad" },
  { value: "mp3_192", label: "MP3 192", desc: "Equilibrado" },
  { value: "opus_160", label: "MP3 128", desc: "Ahorro de datos" },
];

interface MobileNowPlayingProps {
  playback: PlaybackState;
  currentQuality: StreamingQuality;
  onClose: () => void;
  onTogglePause: () => void;
  onNext: () => void;
  onPrev: () => void;
  onSeek: (secs: number) => void;
  onToggleShuffle: () => void;
  onCycleRepeat: (mode: RepeatMode) => void;
  onToggleStar: (song: Song) => void;
  onOpenLyrics: () => void;
  onDownloadSong: (song: Song) => void;
  onSelectQuality: (quality: StreamingQuality, applyNow: boolean) => void;
  onAccent: (rgb: string) => void;
  onOpenConnect?: () => void;
}

export function MobileNowPlaying({
  playback,
  currentQuality,
  onClose,
  onTogglePause,
  onNext,
  onPrev,
  onSeek,
  onToggleShuffle,
  onCycleRepeat,
  onToggleStar,
  onOpenLyrics,
  onDownloadSong,
  onSelectQuality,
  onAccent,
  onOpenConnect,
}: MobileNowPlayingProps) {
  const [showQuality, setShowQuality] = useState(false);
  const song = playback.currentSong;
  if (!song) return null;

  const duration = playback.durationSecs || song.duration || 0;
  const pct = duration > 0 ? Math.min(100, Math.max(0, (playback.positionSecs / duration) * 100)) : 0;

  const nextRepeat: RepeatMode =
    playback.repeat === "off"
      ? "all"
      : playback.repeat === "all"
      ? "one"
      : "off";

  return (
    <div
      className="fixed inset-0 z-50 flex flex-col bg-[#0B0B0F] px-5 pt-6 pb-8 safe-bottom overflow-y-auto overflow-x-hidden"
      onTouchStart={(e) => {
        e.currentTarget.dataset.swipeY = String(e.touches[0]?.clientY ?? 0);
      }}
      onTouchEnd={(e) => {
        const startY = Number(e.currentTarget.dataset.swipeY ?? "0");
        const endY = e.changedTouches[0]?.clientY ?? startY;
        if (endY - startY > 90 && e.currentTarget.scrollTop <= 0) {
          onClose();
        }
      }}
    >
      <div
        className="pointer-events-none fixed inset-0 opacity-30"
        style={{
          background:
            "radial-gradient(circle at 50% 25%, rgba(var(--accent-rgb), 0.55), transparent 65%)",
        }}
      />

      {/* Top bar */}
      <div className="relative flex items-center justify-between">
        <button
          type="button"
          onClick={onClose}
          className="rounded-full p-2 text-white/75 transition hover:bg-white/10 hover:text-white"
          aria-label="Cerrar reproductor"
        >
          <ChevronDown className="h-6 w-6" />
        </button>
        <div className="min-w-0 flex-1 text-center px-2">
          <div className="text-[10px] font-semibold uppercase tracking-widest text-white/45">
            Reproduciendo ahora
          </div>
          <div className="truncate text-xs font-medium text-white/80">
            {song.album}
          </div>
        </div>
        <button
          type="button"
          onClick={() => setShowQuality((v) => !v)}
          className="rounded-full p-2 text-white/75 transition hover:bg-white/10 hover:text-white"
          aria-label="Calidad de audio"
        >
          <SlidersHorizontal className="h-5 w-5" />
        </button>
      </div>

      {/* Quality sheet */}
      {showQuality && (
        <div className="relative mt-3 rounded-2xl border border-white/10 bg-white/[0.06] p-3 backdrop-blur-xl">
          <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-white/50">
            Calidad de reproducción
          </div>
          <div className="grid grid-cols-2 gap-2">
            {QUALITY_OPTIONS.map((opt) => {
              const active = currentQuality === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => {
                    onSelectQuality(opt.value, true);
                    setShowQuality(false);
                  }}
                  className={`rounded-xl border px-3 py-2 text-left transition ${
                    active
                      ? "border-rose-400/60 bg-rose-500/20 text-white"
                      : "border-white/10 bg-white/[0.04] text-white/70"
                  }`}
                >
                  <div className="text-xs font-semibold">{opt.label}</div>
                  <div className="text-[10px] text-white/45">{opt.desc}</div>
                </button>
              );
            })}
          </div>
        </div>
      )}

      {/* Large Cover */}
      <div className="relative my-6 flex flex-1 items-center justify-center">
        <CoverArt
          coverId={song.coverArt}
          alt={song.title}
          size={512}
          rounded="rounded-2xl"
          onAccent={onAccent}
          className="aspect-square w-full max-w-[340px] shadow-2xl ring-1 ring-white/10 object-cover"
        />
      </div>

      {/* Song info + favorite */}
      <div className="relative flex items-center justify-between gap-3">
        <div className="min-w-0 flex-1">
          <div className="truncate text-xl font-bold text-white">{song.title}</div>
          <div className="truncate text-sm text-white/60">{song.artist}</div>
        </div>
        <button
          type="button"
          onClick={() => onToggleStar(song)}
          className="rounded-full p-2 text-white/70 transition hover:bg-white/10"
          aria-label="Favorito"
        >
          <Heart
            className={`h-6 w-6 ${song.starred ? "fill-rose-500 text-rose-500" : ""}`}
          />
        </button>
      </div>

      {/* Seek bar */}
      <div className="relative mt-5">
        <input
          type="range"
          min={0}
          max={duration || 1}
          step={0.5}
          value={Math.min(playback.positionSecs, duration || 1)}
          onChange={(e) => onSeek(Number(e.target.value))}
          className="w-full accent-white"
        />
        <div className="mt-1 flex justify-between text-[11px] text-white/45 tabular-nums">
          <span>{formatDuration(Math.floor(playback.positionSecs))}</span>
          <span className="rounded bg-white/10 px-1.5 py-0.5 text-[10px] font-medium text-white/75">
            {playback.qualityLabel || currentQuality}
          </span>
          <span>{formatDuration(Math.floor(duration))}</span>
        </div>
        <div className="hidden" style={{ width: `${pct}%` }} />
      </div>

      {/* Main controls */}
      <div className="relative mt-5 flex items-center justify-between px-2">
        <button
          type="button"
          onClick={onToggleShuffle}
          className={`p-2 transition ${playback.shuffle ? "text-white" : "text-white/45"}`}
          style={playback.shuffle ? { color: "rgb(var(--accent-rgb))" } : undefined}
        >
          <Shuffle className="h-5 w-5" />
        </button>
        <button type="button" onClick={onPrev} className="p-2 text-white">
          <SkipBack className="h-7 w-7 fill-current" />
        </button>
        <button
          type="button"
          onClick={onTogglePause}
          className="flex h-16 w-16 items-center justify-center rounded-full bg-white text-[#0B0B0F] shadow-xl active:scale-95 transition"
        >
          {playback.isLoading ? (
            <Loader2 className="h-7 w-7 animate-spin" />
          ) : playback.isPlaying ? (
            <Pause className="h-7 w-7 fill-current" />
          ) : (
            <Play className="h-7 w-7 fill-current ml-0.5" />
          )}
        </button>
        <button type="button" onClick={onNext} className="p-2 text-white">
          <SkipForward className="h-7 w-7 fill-current" />
        </button>
        <button
          type="button"
          onClick={() => onCycleRepeat(nextRepeat)}
          className={`p-2 transition ${playback.repeat !== "off" ? "text-white" : "text-white/45"}`}
          style={
            playback.repeat !== "off"
              ? { color: "rgb(var(--accent-rgb))" }
              : undefined
          }
        >
          {playback.repeat === "one" ? (
            <Repeat1 className="h-5 w-5" />
          ) : (
            <Repeat className="h-5 w-5" />
          )}
        </button>
      </div>

      {/* Bottom quick actions */}
      <div className="relative mt-6 flex items-center justify-around border-t border-white/10 pt-4">
        <button
          type="button"
          onClick={() => {
            onClose();
            onOpenLyrics();
          }}
          className="flex items-center gap-2 rounded-xl px-4 py-2 text-xs font-medium text-white/75 transition hover:bg-white/10 hover:text-white"
        >
          <Mic2 className="h-4 w-4" />
          Letras
        </button>
        <button
          type="button"
          onClick={() => onDownloadSong(song)}
          className="flex items-center gap-2 rounded-xl px-4 py-2 text-xs font-medium text-white/75 transition hover:bg-white/10 hover:text-white"
        >
          <Download className="h-4 w-4" />
          Descargar
        </button>
        {onOpenConnect && (
          <button
            type="button"
            onClick={onOpenConnect}
            className="flex items-center gap-2 rounded-xl px-4 py-2 text-xs font-medium text-white/75 transition hover:bg-white/10 hover:text-white"
          >
            <MonitorSpeaker className="h-4 w-4" />
            Dispositivos
          </button>
        )}
      </div>
    </div>
  );
}
