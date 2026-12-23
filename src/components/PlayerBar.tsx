import { useEffect, useRef, useState, type PointerEvent, type WheelEvent } from "react";
import {
  Heart,
  ListMusic,
  Loader2,
  Mic2,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import type { PlaybackState, RepeatMode, Song } from "../types";
import { formatAudioBadge, formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

interface PlayerBarProps {
  playback: PlaybackState;
  showLyrics: boolean;
  showQueue: boolean;
  onTogglePause: () => void;
  onNext: () => void;
  onPrev: () => void;
  onSeek: (secs: number) => void;
  onVolume: (vol: number) => void;
  onToggleShuffle: () => void;
  onCycleRepeat: (next: RepeatMode) => void;
  onToggleStar: (song: Song) => void;
  onToggleLyrics: () => void;
  onToggleQueue: () => void;
  onAccent: (rgb: string) => void;
  onOpenAlbum: (albumId: string) => void;
  onOpenArtist: (artistId: string) => void;
}

export function PlayerBar({
  playback,
  showLyrics,
  showQueue,
  onTogglePause,
  onNext,
  onPrev,
  onSeek,
  onVolume,
  onToggleShuffle,
  onCycleRepeat,
  onToggleStar,
  onToggleLyrics,
  onToggleQueue,
  onAccent,
  onOpenAlbum,
  onOpenArtist,
}: PlayerBarProps) {
  const song = playback.currentSong;
  const barRef = useRef<HTMLDivElement | null>(null);
  const pendingSeekRef = useRef<{ target: number; until: number } | null>(null);
  const [seeking, setSeeking] = useState(false);
  const [draftPos, setDraftPos] = useState(0);
  const [mutedPrev, setMutedPrev] = useState(0.8);

  const duration = playback.durationSecs > 0 ? playback.durationSecs : song?.duration || 0;
  const pendingSeek = pendingSeekRef.current;
  const holdPending =
    !seeking &&
    pendingSeek !== null &&
    Date.now() < pendingSeek.until &&
    Math.abs(playback.positionSecs - pendingSeek.target) > 1.5;

  const displayedPos = seeking
    ? draftPos
    : holdPending
      ? pendingSeek.target
      : playback.positionSecs;
  const progressPct = duration > 0 ? Math.min(100, Math.max(0, (displayedPos / duration) * 100)) : 0;
  const badge = formatAudioBadge(song, playback.qualityLabel);

  useEffect(() => {
    const p = pendingSeekRef.current;
    if (p && (Date.now() >= p.until || Math.abs(playback.positionSecs - p.target) <= 1.5)) {
      pendingSeekRef.current = null;
    }
    if (!seeking && !pendingSeekRef.current) {
      setDraftPos(playback.positionSecs);
    }
  }, [playback.positionSecs, seeking]);

  const nextRepeat: RepeatMode =
    playback.repeat === "off"
      ? "all"
      : playback.repeat === "all"
        ? "one"
        : "off";

  function handleMuteToggle() {
    if (playback.volume > 0.001) {
      setMutedPrev(playback.volume);
      onVolume(0);
    } else {
      onVolume(mutedPrev > 0.05 ? mutedPrev : 0.8);
    }
  }

  function handleVolumeWheel(e: WheelEvent<HTMLDivElement>) {
    e.preventDefault();
    const delta = e.deltaY < 0 ? 0.04 : -0.04;
    const next = Math.min(1, Math.max(0, playback.volume + delta));
    onVolume(Number(next.toFixed(2)));
  }

  function calcSeekSeconds(clientX: number): number {
    const el = barRef.current;
    if (!el || duration <= 0) return 0;
    const rect = el.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    return ratio * duration;
  }

  function handleSeekPointerDown(e: PointerEvent<HTMLDivElement>) {
    if (!song || duration <= 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    pendingSeekRef.current = null;
    setSeeking(true);
    setDraftPos(calcSeekSeconds(e.clientX));
  }

  function handleSeekPointerMove(e: PointerEvent<HTMLDivElement>) {
    if (!seeking || !song) return;
    e.preventDefault();
    setDraftPos(calcSeekSeconds(e.clientX));
  }

  function handleSeekPointerUp(e: PointerEvent<HTMLDivElement>) {
    if (!seeking || !song) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const target = calcSeekSeconds(e.clientX);
    pendingSeekRef.current = { target, until: Date.now() + 650 };
    setSeeking(false);
    setDraftPos(target);
    onSeek(target);
  }

  return (
    <footer className="relative z-30 flex h-[80px] shrink-0 items-center justify-between gap-4 border-t border-white/[0.06] bg-[#111117]/92 px-4 backdrop-blur-2xl">
      {/* Subtle accent tint along top edge */}
      <div
        className="pointer-events-none absolute inset-x-0 top-0 h-[1px] opacity-40 transition-colors duration-700"
        style={{
          background: `linear-gradient(90deg, transparent, rgba(var(--accent-rgb), 0.7), transparent)`,
        }}
      />

      {/* Left: Now Playing + Confirmed Audio Quality Badge */}
      <div className="flex w-[30%] min-w-[220px] items-center gap-3">
        <button
          type="button"
          onClick={() => song?.albumId && onOpenAlbum(song.albumId)}
          disabled={!song?.albumId}
          title={song?.album ? `Ir al álbum: ${song.album}` : undefined}
          className={`shrink-0 rounded-lg focus:outline-none ${
            song?.albumId ? "cursor-pointer transition hover:opacity-90 active:scale-95" : "cursor-default"
          }`}
        >
          <CoverArt
            coverId={song?.coverArt}
            alt={song?.title || "Sin reproducción"}
            size={96}
            rounded="rounded-lg"
            onAccent={onAccent}
            className="h-12 w-12 shrink-0 shadow-md ring-1 ring-white/[0.08]"
          />
        </button>
        <div className="min-w-0 flex-1">
          {song ? (
            <>
              <div className="flex items-center gap-2 min-w-0">
                <button
                  type="button"
                  onClick={() => song.albumId && onOpenAlbum(song.albumId)}
                  disabled={!song.albumId}
                  title={song.album ? `Ir al álbum: ${song.album}` : song.title}
                  className={`min-w-0 truncate text-left text-[13px] font-semibold text-white ${
                    song.albumId ? "cursor-pointer hover:underline" : "cursor-default"
                  }`}
                >
                  {song.title}
                </button>
                {badge && (
                  <span
                    title={`Calidad confirmada: ${badge.format} ${badge.detail}`.trim()}
                    className="shrink-0 inline-flex items-center gap-1 rounded border border-white/[0.12] bg-white/[0.06] px-1.5 py-[1px] text-[9.5px] font-semibold tracking-wide text-white/85 tabular-nums"
                  >
                    <span style={{ color: "rgb(var(--accent-rgb))" }}>
                      {badge.format}
                    </span>
                    {badge.detail && (
                      <span className="text-white/55 font-medium">
                        {badge.detail}
                      </span>
                    )}
                  </span>
                )}
              </div>
              <button
                type="button"
                onClick={() => song.artistId && onOpenArtist(song.artistId)}
                disabled={!song.artistId}
                title={song.artistId ? `Ir al artista: ${song.artist}` : song.artist}
                className={`block max-w-full truncate text-left text-[11.5px] text-white/50 ${
                  song.artistId ? "cursor-pointer hover:text-white/80 hover:underline" : "cursor-default"
                }`}
              >
                {song.artist}
              </button>
            </>
          ) : (
            <div className="text-xs text-white/35">Nada reproduciéndose</div>
          )}
        </div>
        {song && (
          <button
            onClick={() => onToggleStar(song)}
            className={`rounded-lg p-1.5 transition shrink-0 ${
              song.starred
                ? "text-pink-400"
                : "text-white/35 hover:text-white"
            }`}
            title={song.starred ? "Quitar de favoritos" : "Favorito"}
          >
            <Heart className={`h-4 w-4 ${song.starred ? "fill-current" : ""}`} />
          </button>
        )}
      </div>

      {/* Center: Controls & Interactive Pointer Seek Bar */}
      <div className="flex max-w-[520px] flex-1 flex-col items-center gap-1.5">
        <div className="flex items-center gap-4">
          <button
            onClick={onToggleShuffle}
            title="Aleatorio"
            className={`transition ${
              playback.shuffle
                ? "text-white"
                : "text-white/40 hover:text-white/80"
            }`}
            style={
              playback.shuffle
                ? { color: "rgb(var(--accent-rgb))" }
                : undefined
            }
          >
            <Shuffle className="h-[15px] w-[15px]" />
          </button>

          <button
            onClick={onPrev}
            disabled={!song}
            title="Anterior"
            className="text-white/75 transition hover:text-white disabled:opacity-30"
          >
            <SkipBack className="h-[18px] w-[18px] fill-current" />
          </button>

          <button
            onClick={onTogglePause}
            disabled={!song && playback.queue.length === 0}
            title={playback.isPlaying ? "Pausar" : "Reproducir"}
            className="flex h-9 w-9 items-center justify-center rounded-full bg-white text-[#0B0B0F] shadow-lg transition hover:scale-105 active:scale-95 disabled:opacity-40"
          >
            {playback.isLoading ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : playback.isPlaying ? (
              <Pause className="h-4 w-4 fill-current" />
            ) : (
              <Play className="h-4 w-4 fill-current ml-0.5" />
            )}
          </button>

          <button
            onClick={onNext}
            disabled={!song}
            title="Siguiente"
            className="text-white/75 transition hover:text-white disabled:opacity-30"
          >
            <SkipForward className="h-[18px] w-[18px] fill-current" />
          </button>

          <button
            onClick={() => onCycleRepeat(nextRepeat)}
            title={`Repetir: ${playback.repeat}`}
            className={`transition ${
              playback.repeat !== "off"
                ? "text-white"
                : "text-white/40 hover:text-white/80"
            }`}
            style={
              playback.repeat !== "off"
                ? { color: "rgb(var(--accent-rgb))" }
                : undefined
            }
          >
            {playback.repeat === "one" ? (
              <Repeat1 className="h-[15px] w-[15px]" />
            ) : (
              <Repeat className="h-[15px] w-[15px]" />
            )}
          </button>
        </div>

        <div className="flex w-full items-center gap-2.5">
          <span className="w-9 text-right text-[10.5px] tabular-nums text-white/45">
            {formatDuration(displayedPos)}
          </span>
          <div
            ref={barRef}
            onPointerDown={handleSeekPointerDown}
            onPointerMove={handleSeekPointerMove}
            onPointerUp={handleSeekPointerUp}
            onPointerCancel={handleSeekPointerUp}
            className={`group relative flex h-4 flex-1 items-center touch-none ${
              song ? "cursor-pointer" : "cursor-default"
            }`}
            role="slider"
            aria-label="Progreso de reproducción"
            aria-valuemin={0}
            aria-valuemax={Math.floor(duration)}
            aria-valuenow={Math.floor(displayedPos)}
          >
            <div className="relative h-[4px] w-full overflow-hidden rounded-full bg-white/15 group-hover:h-[5px] transition-[height]">
              <div
                className="h-full w-full origin-left rounded-full will-change-transform"
                style={{
                  transform: `scaleX(${progressPct / 100})`,
                  backgroundColor: song
                    ? "rgb(var(--accent-rgb))"
                    : "rgba(255,255,255,0.4)",
                }}
              />
            </div>
            {song && (
              <div
                className={`pointer-events-none absolute top-1/2 h-3 w-3 rounded-full bg-white shadow-[0_2px_8px_rgba(0,0,0,0.55)] ${
                  seeking
                    ? "opacity-100"
                    : "opacity-0 group-hover:opacity-100 transition-opacity"
                }`}
                style={{
                  left: `${progressPct}%`,
                  transform: seeking
                    ? "translate3d(-50%, -50%, 0) scale(1.12)"
                    : "translate3d(-50%, -50%, 0) scale(1)",
                }}
              />
            )}
          </div>
          <span className="w-9 text-[10.5px] tabular-nums text-white/45">
            {formatDuration(duration)}
          </span>
        </div>
      </div>

      {/* Right: Lyrics, Queue, Volume (with mouse-wheel support) */}
      <div className="flex w-[26%] min-w-[180px] items-center justify-end gap-2">
        <button
          onClick={onToggleLyrics}
          title="Letras"
          className={`rounded-lg p-1.5 transition ${
            showLyrics
              ? "bg-white/15 text-white"
              : "text-white/45 hover:bg-white/[0.07] hover:text-white"
          }`}
          style={showLyrics ? { color: "rgb(var(--accent-rgb))" } : undefined}
        >
          <Mic2 className="h-4 w-4" />
        </button>

        <button
          onClick={onToggleQueue}
          title="Cola de reproducción"
          className={`rounded-lg p-1.5 transition ${
            showQueue
              ? "bg-white/15 text-white"
              : "text-white/45 hover:bg-white/[0.07] hover:text-white"
          }`}
          style={showQueue ? { color: "rgb(var(--accent-rgb))" } : undefined}
        >
          <ListMusic className="h-4 w-4" />
        </button>

        <div
          onWheel={handleVolumeWheel}
          className="flex items-center gap-1.5 pl-1 py-2"
          title={`Volumen: ${Math.round(playback.volume * 100)}% (usa la rueda del ratón)`}
        >
          <button
            onClick={handleMuteToggle}
            className="text-white/50 transition hover:text-white"
            title="Silenciar"
          >
            {playback.volume <= 0.001 ? (
              <VolumeX className="h-4 w-4" />
            ) : (
              <Volume2 className="h-4 w-4" />
            )}
          </button>
          <input
            type="range"
            min={0}
            max={1}
            step={0.01}
            value={playback.volume}
            onChange={(e) => onVolume(Number(e.target.value))}
            className="pulse-slider w-20"
            aria-label="Volumen"
          />
        </div>
      </div>
    </footer>
  );
}
