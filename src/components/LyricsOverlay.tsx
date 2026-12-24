import { useEffect, useMemo, useRef, useState } from "react";
import { Loader2, Mic2, X } from "lucide-react";
import { api } from "../api";
import type { LyricsPayload, Song } from "../types";
import { CoverArt } from "./CoverArt";

interface LyricsOverlayProps {
  embedded?: boolean;
  song: Song | null;
  positionSecs: number;
  onSeek: (secs: number) => void;
  onClose: () => void;
  onAccent: (rgb: string) => void;
}

export function LyricsOverlay({
  embedded = false,
  song,
  positionSecs,
  onSeek,
  onClose,
  onAccent,
}: LyricsOverlayProps) {
  const [lyrics, setLyrics] = useState<LyricsPayload | null>(null);
  const [loading, setLoading] = useState(false);
  const lyricsScroller = useRef<HTMLDivElement | null>(null);
  const activeLineRef = useRef<HTMLButtonElement | null>(null);
  const following = useRef(true);
  const scrollTimer = useRef<number>();
  const [browsing, setBrowsing] = useState(false);

  function resumeFollowing() {
    window.clearTimeout(scrollTimer.current);
    following.current = true;
    setBrowsing(false);
  }

  function browseLyrics() {
    window.clearTimeout(scrollTimer.current);
    if (!following.current || !activeLineRef.current) return;
    following.current = false;
    setBrowsing(true);
    const scroller = lyricsScroller.current;
    if (scroller) scroller.scrollTo({top: scroller.scrollTop, behavior: "instant"});
  }

  function followIfCentered() {
    const scroller = lyricsScroller.current;
    const line = activeLineRef.current;
    if (following.current || !scroller || !line) return;
    const bounds = scroller.getBoundingClientRect();
    const active = line.getBoundingClientRect();
    if (Math.abs((active.top + active.bottom - bounds.top - bounds.bottom) / 2) <= bounds.height * .16) {
      resumeFollowing();
    }
  }

  useEffect(() => {
    let active = true;
    resumeFollowing();
    if (!song) {
      setLyrics(null);
      return;
    }
    setLoading(true);
    api
      .getLyrics(song)
      .then((res) => {
        if (active) setLyrics(res);
      })
      .catch(() => {
        if (active) {
          setLyrics({ source: "none", synced: false, lines: [], plain: null });
        }
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [song?.id]);

  const activeIndex = useMemo(() => {
    if (!lyrics || !lyrics.synced || lyrics.lines.length === 0) return -1;
    const ms = positionSecs * 1000 + 250;
    let idx = 0;
    for (let i = 0; i < lyrics.lines.length; i++) {
      if (lyrics.lines[i].timeMs <= ms) {
        idx = i;
      } else {
        break;
      }
    }
    return idx;
  }, [lyrics, positionSecs]);

  useEffect(() => {
    const line = activeLineRef.current;
    const scroller = lyricsScroller.current;
    if (browsing || !following.current || !line || !scroller) return;
    const offset = line.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    scroller.scrollTo({
      top: scroller.scrollTop + offset - (scroller.clientHeight - line.clientHeight) / 2,
      behavior: reducedMotion ? "instant" : "smooth",
    });
  }, [activeIndex, browsing]);

  useEffect(() => () => window.clearTimeout(scrollTimer.current), []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div role={embedded ? "region" : undefined} aria-label={embedded ? "Letras de la canción" : undefined}
      className={embedded
        ? "relative flex h-[clamp(180px,38dvh,340px)] w-full max-w-[340px] flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#16151b]"
        : "fixed inset-0 bottom-[78px] z-20 flex flex-col overflow-hidden bg-[#0B0B0F] animate-overlay-in"}>

      {/* Dynamic tinted backdrop */}
      <div
        className="pointer-events-none absolute inset-0 transition-all duration-700"
        style={{
          background: `radial-gradient(circle at 22% 45%, rgba(var(--accent-rgb), 0.36), transparent 55%),
                       radial-gradient(circle at 80% 70%, rgba(var(--accent-rgb), 0.16), transparent 50%),
                       linear-gradient(180deg, rgba(11,11,15,0.65) 0%, #0B0B0F 100%)`,
        }}
      />

      {/* Top bar */}
      {!embedded && <div
        data-tauri-drag-region
        className="relative z-10 flex items-center justify-between px-6 pt-5 pb-2"
      >
        <div className="flex items-center gap-2 text-xs font-medium text-white/55">
          {lyrics && lyrics.source !== "none" && (
            <span className="rounded-full border border-white/10 bg-white/[0.06] px-2.5 py-0.5 text-[11px] text-white/70">
              {lyrics.source === "navidrome" ? "Navidrome .lrc" : "lrclib.net"}
            </span>
          )}
        </div>
        <button
          onClick={onClose}
          className="rounded-full bg-white/[0.08] p-2 text-white/70 backdrop-blur-md transition hover:bg-white/[0.16] hover:text-white"
          title="Cerrar letras (Esc)"
        >
          <X className="h-4 w-4" />
        </button>
      </div>}

      {/* Main 2-column Apple Music layout */}
      <div className={embedded ? "relative z-10 flex min-h-0 w-full flex-1 overflow-hidden" : "relative z-10 mx-auto flex w-full max-w-6xl flex-1 items-center gap-12 overflow-hidden px-10 pb-8"}>
        {/* Left: Large artwork & meta */}
        {!embedded && <div className="hidden md:flex w-[340px] shrink-0 flex-col items-start">
          <CoverArt
            coverId={song?.coverArt}
            alt={song?.title || "Portada"}
            size={640}
            rounded="rounded-2xl"
            onAccent={onAccent}
            className="aspect-square w-full shadow-[0_28px_80px_-16px_rgba(0,0,0,0.8)] ring-1 ring-white/10"
          />
          {song && (
            <div className="mt-6 w-full">
              <h2 className="truncate text-2xl font-bold tracking-tight text-white">
                {song.title}
              </h2>
              <p className="mt-1 truncate text-base text-white/60">
                {song.artist}
              </p>
              {song.album && (
                <p className="mt-0.5 truncate text-sm text-white/35">
                  {song.album}
                </p>
              )}
            </div>
          )}
        </div>}

        {/* Right: Synced Lyrics */}
        <div ref={lyricsScroller} onWheel={browseLyrics} onTouchMove={browseLyrics}
          onPointerDown={event => { if (event.target === event.currentTarget) browseLyrics(); }}
          onKeyDown={event => { if (["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End"].includes(event.key)) browseLyrics(); }}
          onScroll={() => {
            if (following.current) return;
            window.clearTimeout(scrollTimer.current);
            scrollTimer.current = window.setTimeout(followIfCentered, 350);
          }} className={embedded ? "flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain px-5 py-6" : "flex h-full flex-1 flex-col overflow-y-auto py-24 px-5"}>
          {!song ? (
            <div className="m-auto text-center text-white/40">
              <Mic2 className="mx-auto mb-3 h-10 w-10 opacity-40" />
              <p>Reproduce una canción para ver sus letras</p>
            </div>
          ) : loading ? (
            <div className="m-auto flex items-center gap-2.5 text-white/50">
              <Loader2 className="h-5 w-5 animate-spin" />
              Buscando letras…
            </div>
          ) : lyrics?.synced && lyrics.lines.length > 0 ? (
            <div className="space-y-5 text-center md:text-left">
              {lyrics.lines.map((line, i) => {
                const isActive = i === activeIndex;
                const isPast = i < activeIndex;
                return (
                  <button
                    key={`${line.timeMs}-${i}`}
                    ref={isActive ? activeLineRef : null}
                    onClick={() => { onSeek(line.timeMs / 1000); resumeFollowing(); }}
                    className={`block w-full origin-left text-left text-2xl md:text-3xl font-bold leading-snug tracking-tight transition-all duration-300 ${
                      isActive
                        ? "scale-[1.02] text-white opacity-100"
                        : isPast
                          ? "text-white/35 hover:text-white/70"
                          : "text-white/25 hover:text-white/65"
                    }`}
                  >
                    {line.text || "♪"}
                  </button>
                );
              })}
            </div>
          ) : lyrics?.plain ? (
            <div className="whitespace-pre-line text-xl leading-relaxed text-white/75 font-medium">
              {lyrics.plain}
            </div>
          ) : (
            <div className="m-auto text-center text-white/40">
              <Mic2 className="mx-auto mb-3 h-10 w-10 opacity-30" />
              <p className="text-base font-medium text-white/60">
                No se encontraron letras
              </p>
              <p className="mt-1 text-xs text-white/35">
                Añade un archivo .lrc en Navidrome o activa el fallback a
                lrclib.net en Ajustes.
              </p>
            </div>
          )}
        </div>
      </div>
      {browsing && <button type="button" onClick={resumeFollowing}
        className="absolute bottom-2 left-1/2 z-20 -translate-x-1/2 whitespace-nowrap rounded-full bg-[#292733] px-4 py-2 text-xs text-white shadow-lg">
        Volver a la letra actual
      </button>}
    </div>
  );
}
