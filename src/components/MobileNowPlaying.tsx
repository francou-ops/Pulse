import { useRef, useState } from "react";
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
import { LyricsOverlay } from "./LyricsOverlay";
import { CoverArt } from "./CoverArt";

const QUALITY_OPTIONS: { value: StreamingQuality; label: string; desc: string }[] = [
  { value: "original", label: "Original", desc: "Sin transcodificar" },
  { value: "mp3_320", label: "MP3 320", desc: "Alta calidad" },
  { value: "mp3_192", label: "MP3 192", desc: "Equilibrado" },
  { value: "opus_160", label: "MP3 128", desc: "Ahorro de datos" },
];

interface MobileNowPlayingProps {
  remote?: boolean;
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
  onOpenSongContext: (song: Song, kind: "album" | "artist") => void;
  showLyrics: boolean;
  onToggleLyrics: () => void;
  onDownloadSong: (song: Song) => void;
  onSelectQuality: (quality: StreamingQuality, applyNow: boolean) => void;
  onAccent: (rgb: string) => void;
  onOpenConnect?: () => void;
}

export function MobileNowPlaying({
  remote = false,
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
  onOpenSongContext,
  showLyrics,
  onToggleLyrics,
  onDownloadSong,
  onSelectQuality,
  onAccent,
  onOpenConnect,
}: MobileNowPlayingProps) {
  const [showQuality, setShowQuality] = useState(false);
  const [closing, setClosing] = useState(false);
  const [preview, setPreview] = useState<number | null>(null);
  const pointer = useRef<number | null>(null);
  function positionAt(event: React.PointerEvent<HTMLInputElement>, duration: number) {
    const { left, width } = event.currentTarget.getBoundingClientRect();
    return Math.max(0, Math.min(1, (event.clientX - left) / Math.max(1, width))) * duration;
  }
  const close = () => {
    if (closing) return;
    setClosing(true);
    window.setTimeout(onClose, matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 200);
  };
  const song = playback.currentSong;
  if (!song) return null;

  const duration = playback.durationSecs || song.duration || 0;
  const position = preview ?? playback.positionSecs;
  const pct = duration > 0 ? Math.min(100, position / duration * 100) : 0;

  const nextRepeat: RepeatMode =
    playback.repeat === "off"
      ? "all"
      : playback.repeat === "all"
      ? "one"
      : "off";

  return (
    <div
      className={`tinta-expanded fixed inset-0 z-50 flex flex-col bg-[#0B0B0F] px-5 pt-6 pb-8 safe-bottom overflow-y-auto overscroll-contain overflow-x-hidden pulse-player-sheet ${closing ? "pulse-player-sheet-exit" : ""}`}
      onTouchStart={(e) => {
        if ((e.target as HTMLElement).closest("button, input, [role=slider], [role=region]")) return;
        e.currentTarget.dataset.swipeY = String(e.touches[0]?.clientY ?? 0);
      }}
      onTouchEnd={(e) => {
        const swipeY = e.currentTarget.dataset.swipeY;
        delete e.currentTarget.dataset.swipeY;
        if (swipeY === undefined) return;
        const startY = Number(swipeY);
        const endY = e.changedTouches[0]?.clientY ?? startY;
        if (endY - startY > 90 && e.currentTarget.scrollTop <= 0) {
          close();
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
          onClick={close}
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
          disabled={remote}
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
                      ? "border-[rgb(var(--accent-rgb)/.55)] bg-[rgb(var(--accent-rgb)/.15)] text-[rgb(var(--accent-rgb))]"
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
      <div className="tinta-large-cover relative my-6 flex flex-1 items-center justify-center">
        {showLyrics ? (
          <LyricsOverlay embedded song={song} positionSecs={playback.positionSecs}
            onSeek={onSeek} onClose={onToggleLyrics} onAccent={onAccent}/>
        ) : <CoverArt
          coverId={song.coverArt}
          alt={song.title}
          size={512}
          rounded="rounded-2xl"
          onAccent={onAccent}
          className="aspect-square w-full max-w-[340px] shadow-2xl ring-1 ring-white/10 object-cover"
        />}
      </div>

      {/* Song info + favorite */}
      <div className="relative flex items-center justify-between gap-3">
        <div className="min-w-0 flex-1">
          <button type="button" onClick={() => onOpenSongContext(song, "album")}
            title="Abrir álbum" aria-label={`Abrir álbum de ${song.title}`}
            className="block max-w-full truncate text-left text-xl font-bold text-white hover:underline">
            {song.title}
          </button>
          <button type="button" onClick={() => onOpenSongContext(song, "artist")}
            title="Abrir artista" aria-label={`Abrir artista ${song.artist}`}
            className="block max-w-full truncate py-1 text-left text-sm text-[rgb(var(--accent-rgb))] hover:underline">
            {song.artist}
          </button>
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
          aria-label="Posición de reproducción"
          min={0}
          max={duration || 1}
          disabled={!duration}
          step={0.1}
          value={Math.min(position, duration || 1)}
          onPointerDown={event => {
            if (event.button !== 0 || pointer.current !== null) return;
            event.preventDefault();
            pointer.current = event.pointerId;
            setPreview(positionAt(event, duration));
            event.currentTarget.setPointerCapture(event.pointerId);
          }}
          onPointerMove={event => {
            if (pointer.current === event.pointerId) setPreview(positionAt(event, duration));
          }}
          onPointerUp={event => {
            if (pointer.current !== event.pointerId) return;
            pointer.current = null;
            const target = positionAt(event, duration);
            setPreview(target);
            onSeek(target);
            window.setTimeout(() => {
              if (pointer.current === null) setPreview(null);
            }, 350);
          }}
          onPointerCancel={() => {
            pointer.current = null;
            setPreview(null);
          }}
          onChange={event => {
            const target = Number(event.currentTarget.value);
            if (pointer.current === null) {
              onSeek(target);
            }
          }}
          className="pulse-mobile-seek w-full touch-none"
          style={{ background: `linear-gradient(to right, white ${pct}%, #ffffff30 ${pct}%)` }}
        />
        <div className="mt-1 flex justify-between text-[11px] text-white/45 tabular-nums">
          <span>{formatDuration(Math.floor(position))}</span>
          <span className="rounded bg-[rgb(var(--accent-rgb)/.15)] px-1.5 py-0.5 text-[10px] font-medium text-[rgb(var(--accent-rgb))]">
            {remote ? "Salida remota" : playback.qualityLabel === "Original" ? (song.suffix?.toUpperCase() || "Original") : playback.qualityLabel || currentQuality}
          </span>
          <span>{formatDuration(Math.floor(duration))}</span>
        </div>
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
          className="flex h-16 w-16 items-center justify-center rounded-full bg-[rgb(var(--accent-rgb))] text-[#151418] shadow-xl active:scale-95 transition"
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

      <div className="relative mt-6 flex items-center justify-center gap-2 border-t border-white/10 pt-3">
        <button type="button" onClick={() => onDownloadSong(song)} aria-label="Descargar"
          className="grid h-11 w-11 shrink-0 place-items-center rounded-full text-white/70 hover:bg-white/10">
          <Download className="h-[18px] w-[18px]" />
        </button>
        <button type="button" onClick={onToggleLyrics} aria-pressed={showLyrics}
          className="flex min-h-11 items-center gap-2 rounded-full px-3 text-xs font-medium text-white/75 hover:bg-white/10 aria-pressed:bg-[rgb(var(--accent-rgb)/.15)] aria-pressed:text-[rgb(var(--accent-rgb))]">
          <Mic2 className="h-4 w-4" /> Letras
        </button>
        {onOpenConnect && (
          <button type="button" onClick={onOpenConnect}
            className="flex min-h-11 items-center gap-2 rounded-full px-3 text-xs font-medium text-white/75 hover:bg-white/10">
            <MonitorSpeaker className="h-4 w-4" /> Salida de audio
          </button>
        )}
      </div>
    </div>
  );
}
