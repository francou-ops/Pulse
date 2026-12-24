import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  AlertCircle,
  CheckCircle2,
  Disc3,
  Download,
  Loader2,
  Music2,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { api } from "../api";
import type { MusicReqJob, MusicReqSearchItem } from "../types";
import { formatBytes, formatDuration, formatEta } from "../utils";

interface RequestViewProps {
  initialQuery?: string;
  musicReqUrl: string;
  onJobCompleted: () => void;
}

const ACTIVE_STATUSES = new Set(["queued", "searching", "downloading", "tagging"]);

const STATUS_META: Record<
  MusicReqJob["status"],
  { label: string; color: string }
> = {
  queued: { label: "En espera", color: "text-white/55" },
  searching: { label: "Buscando", color: "text-amber-300" },
  downloading: { label: "Descargando", color: "text-sky-300" },
  tagging: { label: "Etiquetando + letra", color: "text-violet-300" },
  done: { label: "Listo en Navidrome", color: "text-emerald-300" },
  error: { label: "Error", color: "text-red-300" },
};

function RemoteCover({ url, alt }: { url: string | null; alt: string }) {
  const [src, setSrc] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    if (!url) {
      setSrc(null);
      return;
    }
    api
      .fetchRemoteImage(url)
      .then((res) => {
        if (active) setSrc(res.dataUrl);
      })
      .catch(() => {
        if (active) setSrc(null);
      });
    return () => {
      active = false;
    };
  }, [url]);

  return (
    <div className="relative h-full w-full overflow-hidden rounded-xl bg-[#1C1C26]">
      {src ? (
        <img
          src={src}
          alt={alt}
          loading="lazy"
          decoding="async"
          className="h-full w-full object-cover"
        />
      ) : (
        <div className="flex h-full w-full items-center justify-center text-white/20">
          <Disc3 className="h-1/3 w-1/3" strokeWidth={1.5} />
        </div>
      )}
    </div>
  );
}

function itemKey(title: string, artist: string): string {
  return `${artist.trim().toLowerCase()}::${title.trim().toLowerCase()}`;
}

export function RequestView({ initialQuery = "", musicReqUrl, onJobCompleted }: RequestViewProps) {
  const [query, setQuery] = useState(initialQuery);
  const [filterType, setFilterType] = useState<"track" | "album">("track");
  const [results, setResults] = useState<MusicReqSearchItem[]>([]);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);

  const [jobs, setJobs] = useState<MusicReqJob[]>([]);
  const [jobsError, setJobsError] = useState<string | null>(null);
  const [loadingJobs, setLoadingJobs] = useState(false);
  const [requestingIds, setRequestingIds] = useState<Set<string>>(new Set());
  const [resolvingAlbumId, setResolvingAlbumId] = useState<string | null>(null);

  // Album tracklist modal state
  const [selectedAlbum, setSelectedAlbum] = useState<MusicReqSearchItem | null>(
    null
  );
  const [albumTracks, setAlbumTracks] = useState<MusicReqSearchItem[]>([]);
  const [loadingTracks, setLoadingTracks] = useState(false);
  const [tracksError, setTracksError] = useState<string | null>(null);

  // Safe replacement confirmation modal state
  const [replaceTarget, setReplaceTarget] = useState<MusicReqSearchItem | null>(
    null
  );

  const prevDoneIdsRef = useRef<Set<string>>(new Set());
  const firstJobsFetchRef = useRef(true);

  const fetchJobs = useCallback(
    async (silent = false) => {
      if (!silent) setLoadingJobs(true);
      try {
        const list = await api.musicReqJobs();
        setJobs(list);
        setJobsError(null);

        // Trigger Navidrome refresh ONLY when a job transitions into "done"
        const currentDone = new Set(
          list.filter((j) => j.status === "done").map((j) => j.jobId)
        );
        if (!firstJobsFetchRef.current) {
          let hasNewDone = false;
          for (const id of currentDone) {
            if (!prevDoneIdsRef.current.has(id)) {
              hasNewDone = true;
              break;
            }
          }
          if (hasNewDone) {
            onJobCompleted();
          }
        }
        firstJobsFetchRef.current = false;
        prevDoneIdsRef.current = currentDone;
      } catch (err) {
        setJobsError(typeof err === "string" ? err : String(err));
      } finally {
        if (!silent) setLoadingJobs(false);
      }
    },
    [onJobCompleted]
  );

  // Initial fetch when opening tab
  useEffect(() => {
    fetchJobs(false);
  }, [fetchJobs, musicReqUrl]);

  // Poll every 2s ONLY while there are active jobs
  const hasActiveJobs = useMemo(
    () => jobs.some((j) => ACTIVE_STATUSES.has(j.status)),
    [jobs]
  );

  useEffect(() => {
    if (!hasActiveJobs) return;
    const timer = setInterval(() => {
      fetchJobs(true);
    }, 2000);
    return () => clearInterval(timer);
  }, [hasActiveJobs, fetchJobs]);

  // Close modals with Escape
  useEffect(() => {
    if (!selectedAlbum && !replaceTarget) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (replaceTarget) {
          setReplaceTarget(null);
        } else {
          setSelectedAlbum(null);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedAlbum, replaceTarget]);

  // Debounced search against music-req backend
  useEffect(() => {
    const q = query.trim();
    if (!q) {
      setResults([]);
      setSearchError(null);
      setSearching(false);
      return;
    }
    setSearching(true);
    setSearchError(null);
    const timer = setTimeout(() => {
      api
        .musicReqSearch(q, filterType)
        .then((items) => {
          setResults(items);
          setSearchError(null);
        })
        .catch((err) => {
          setResults([]);
          setSearchError(typeof err === "string" ? err : String(err));
        })
        .finally(() => setSearching(false));
    }, 300);
    return () => clearTimeout(timer);
  }, [query, filterType, musicReqUrl]);

  // Map existing jobs by artist+title to prevent duplicate requests
  const jobByKey = useMemo(() => {
    const map = new Map<string, MusicReqJob>();
    for (const job of jobs) {
      const k = itemKey(job.title, job.artist);
      if (
        !map.has(k) ||
        ACTIVE_STATUSES.has(job.status) ||
        job.status === "done"
      ) {
        map.set(k, job);
      }
    }
    return map;
  }, [jobs]);

  async function openAlbumTracks(album: MusicReqSearchItem) {
    setSelectedAlbum(album);
    setAlbumTracks([]);
    setTracksError(null);
    setLoadingTracks(true);
    try {
      const tracks = await api.musicReqAlbumTracks(album.id);
      setAlbumTracks(tracks);
    } catch (err) {
      setTracksError(typeof err === "string" ? err : String(err));
    } finally {
      setLoadingTracks(false);
    }
  }

  async function handleOpenAlbumFromItem(item: MusicReqSearchItem) {
    if (item.type === "album" || filterType === "album") {
      await openAlbumTracks(item);
      return;
    }
    if (item.albumId) {
      await openAlbumTracks({
        ...item,
        id: item.albumId,
        type: "album",
        title: item.album || item.title,
      });
      return;
    }
    if (!item.album.trim()) return;
    setResolvingAlbumId(item.id);
    setSearchError(null);
    try {
      const found = await api.musicReqSearch(
        `${item.artist} ${item.album}`.trim(),
        "album"
      );
      if (found.length > 0) {
        await openAlbumTracks(found[0]);
      } else {
        setSearchError(`No se encontró el álbum "${item.album}" de ${item.artist}.`);
      }
    } catch (err) {
      setSearchError(typeof err === "string" ? err : String(err));
    } finally {
      setResolvingAlbumId(null);
    }
  }

  function handleSearchArtistAlbums(artist: string) {
    const clean = artist.trim();
    if (!clean) return;
    setReplaceTarget(null);
    setSelectedAlbum(null);
    setFilterType("album");
    setQuery(clean);
  }

  async function handleRequest(
    item: MusicReqSearchItem,
    opts?: { replace?: boolean; replacePath?: string }
  ) {
    setRequestingIds((prev) => new Set(prev).add(item.id));
    setSearchError(null);
    try {
      await api.musicReqRequest({
        type: item.type,
        title: item.title,
        artist: item.artist,
        album: item.album,
        year: item.year ?? null,
        durationSec: item.durationSec,
        coverUrl: item.coverUrl,
        ...(opts?.replace
          ? {
              replace: true,
              ...(opts.replacePath ? { replacePath: opts.replacePath } : {}),
            }
          : {}),
      });
      await fetchJobs(true);
    } catch (err) {
      setSearchError(typeof err === "string" ? err : String(err));
    } finally {
      setRequestingIds((prev) => {
        const next = new Set(prev);
        next.delete(item.id);
        return next;
      });
    }
  }

  async function handleDeleteJob(jobId: string) {
    try {
      await api.musicReqDeleteJob(jobId);
      setJobs((prev) => prev.filter((j) => j.jobId !== jobId));
    } catch (err) {
      setJobsError(typeof err === "string" ? err : String(err));
    }
  }

  function renderActionBadge(item: MusicReqSearchItem, fullLabel = false) {
    const existingJob = jobByKey.get(itemKey(item.title, item.artist));
    const isSubmitting = requestingIds.has(item.id);
    const statusInfo = existingJob ? STATUS_META[existingJob.status] : null;

    if (existingJob && ACTIVE_STATUSES.has(existingJob.status)) {
      return (
        <div
          className={`shrink-0 flex items-center gap-1.5 rounded-xl border border-white/[0.08] bg-white/[0.05] px-2.5 py-1.5 text-[11px] font-medium ${statusInfo?.color || "text-white/70"}`}
        >
          <Loader2 className="h-3.5 w-3.5 animate-spin" />
          <span className="max-w-[110px] truncate tabular-nums">
            {existingJob.status === "downloading"
              ? `${Math.round(existingJob.progress)}%`
              : "En cola"}
          </span>
        </div>
      );
    }

    if (item.inLibrary) {
      return (
        <button
          type="button"
          disabled={isSubmitting}
          onClick={(e) => {
            e.stopPropagation();
            setReplaceTarget(item);
          }}
          title="Ya está en tu biblioteca (clic para reemplazar)"
          className="shrink-0 flex items-center gap-1 rounded-xl border border-emerald-400/25 bg-emerald-500/15 px-2.5 py-1.5 text-[11px] font-semibold text-emerald-300 transition hover:border-emerald-400/40 hover:bg-emerald-500/25 disabled:opacity-50"
        >
          {isSubmitting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
          <span>Ya está ✓</span>
        </button>
      );
    }

    if (existingJob && existingJob.status === "done") {
      return (
        <div className="shrink-0 flex items-center gap-1.5 rounded-xl border border-white/[0.08] bg-white/[0.05] px-2.5 py-1.5 text-[11px] font-medium text-emerald-300">
          <CheckCircle2 className="h-3.5 w-3.5" />
          <span>Descargada</span>
        </div>
      );
    }

    return (
      <button
        type="button"
        disabled={isSubmitting}
        onClick={(e) => {
          e.stopPropagation();
          handleRequest(item);
        }}
        className="shrink-0 flex items-center gap-1.5 rounded-xl bg-white px-3 py-1.5 text-xs font-semibold text-[#0B0B0F] transition hover:bg-white/90 active:scale-[0.98] disabled:opacity-50"
      >
        {isSubmitting ? (
          <Loader2 className="h-3.5 w-3.5 animate-spin" />
        ) : (
          <Download className="h-3.5 w-3.5" />
        )}
        {fullLabel ? "Descargar álbum completo" : "Descargar"}
      </button>
    );
  }

  return (
    <div className="space-y-8">
      {/* Header */}
      <div className="flex flex-col sm:flex-row sm:items-end justify-between gap-3">
        <div>
          <div className="flex items-center gap-2 text-xs font-medium text-white/45 mb-1">
            <Sparkles
              className="h-3.5 w-3.5"
              style={{ color: "rgb(var(--accent-rgb))" }}
            />
            <span>Discover · music-req</span>
          </div>
          <h1 className="text-3xl font-bold tracking-tight text-white">Pedir</h1>
          <p className="mt-1 text-sm text-white/45">
            Busca cualquier canción o álbum y mándalo directo a tu servidor Navidrome.
          </p>
        </div>

        {/* Filter Tabs */}
        <div className="flex items-center gap-1 rounded-xl border border-white/[0.08] bg-white/[0.04] p-1 w-fit">
          <button
            onClick={() => setFilterType("track")}
            className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition ${
              filterType === "track"
                ? "bg-white text-[#0B0B0F]"
                : "text-white/60 hover:text-white"
            }`}
          >
            <Music2 className="h-3.5 w-3.5" />
            Canciones
          </button>
          <button
            onClick={() => setFilterType("album")}
            className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition ${
              filterType === "album"
                ? "bg-white text-[#0B0B0F]"
                : "text-white/60 hover:text-white"
            }`}
          >
            <Disc3 className="h-3.5 w-3.5" />
            Álbumes
          </button>
        </div>
      </div>

      {/* Search bar */}
      <div className="relative">
        {searching ? (
          <Loader2 className="pointer-events-none absolute left-4 top-1/2 h-4 w-4 -translate-y-1/2 animate-spin text-white/50" />
        ) : (
          <Search className="pointer-events-none absolute left-4 top-1/2 h-4 w-4 -translate-y-1/2 text-white/40" />
        )}
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={
            filterType === "track"
              ? "Buscar canción (clic en artista o álbum para explorar)…"
              : "Buscar álbum completo (clic en un álbum para ver pistas)…"
          }
          className="w-full rounded-2xl border border-white/[0.08] bg-[#14141B]/90 py-3.5 pl-11 pr-4 text-sm text-white placeholder:text-white/30 outline-none transition focus:border-white/25 focus:ring-2 focus:ring-white/10"
        />
      </div>

      {searchError && (
        <div className="flex items-center gap-2 rounded-xl border border-red-500/25 bg-red-500/10 px-4 py-3 text-xs text-red-200">
          <AlertCircle className="h-4 w-4 shrink-0" />
          <span>{searchError}</span>
        </div>
      )}

      {/* Search Results */}
      {query.trim() && (
        <section className="space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold text-white/80">
              Resultados ({results.length})
            </h2>
          </div>

          {!searching && results.length === 0 && !searchError ? (
            <div className="rounded-2xl border border-white/[0.06] bg-white/[0.02] p-10 text-center text-xs text-white/40">
              No se encontraron resultados para “{query}”.
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3">
              {results.map((item) => {
                const isAlbum = filterType === "album" || item.type === "album";
                const isResolving = resolvingAlbumId === item.id;
                return (
                  <div
                    key={item.id}
                    onClick={() => isAlbum && handleOpenAlbumFromItem(item)}
                    className={`flex items-center gap-3 rounded-2xl border border-white/[0.06] bg-[#14141B]/80 p-3 transition hover:border-white/[0.12] hover:bg-[#191922] ${
                      isAlbum ? "cursor-pointer" : ""
                    }`}
                  >
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        handleOpenAlbumFromItem(item);
                      }}
                      title={`Ver pistas de ${item.album || item.title}`}
                      className="h-14 w-14 shrink-0 shadow-md rounded-xl transition hover:opacity-90"
                    >
                      <RemoteCover url={item.coverUrl} alt={item.title} />
                    </button>
                    <div className="min-w-0 flex-1">
                      {isAlbum ? (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            handleOpenAlbumFromItem(item);
                          }}
                          title={`Ver pistas de ${item.title}`}
                          className="block max-w-full truncate text-left text-sm font-semibold text-white hover:underline"
                        >
                          {item.title}
                        </button>
                      ) : (
                        <div className="truncate text-sm font-semibold text-white">
                          {item.title}
                        </div>
                      )}
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          handleSearchArtistAlbums(item.artist);
                        }}
                        title={`Ver todos los álbumes de ${item.artist}`}
                        className="block max-w-full truncate text-left text-xs text-white/55 hover:text-white/90 hover:underline"
                      >
                        {item.artist}
                      </button>
                      <div className="mt-0.5 flex items-center gap-1 truncate text-[11px] text-white/35 tabular-nums">
                        {!isAlbum && item.album ? (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              handleOpenAlbumFromItem(item);
                            }}
                            title={`Ver pistas de ${item.album}`}
                            className="inline-flex items-center gap-1 truncate text-left hover:text-white/75 hover:underline"
                          >
                            {isResolving && (
                              <Loader2 className="h-2.5 w-2.5 animate-spin shrink-0" />
                            )}
                            <span className="truncate">{item.album}</span>
                          </button>
                        ) : (
                          <span className="truncate">{item.album}</span>
                        )}
                        {typeof item.year === "number" && (
                          <span className="shrink-0">· {item.year}</span>
                        )}
                        {item.durationSec > 0 && (
                          <span className="shrink-0">
                            · {formatDuration(item.durationSec)}
                          </span>
                        )}
                        {isAlbum && (
                          <span className="shrink-0">· Ver pistas</span>
                        )}
                      </div>
                    </div>
                    {renderActionBadge(item)}
                  </div>
                );
              })}
            </div>
          )}
        </section>
      )}

      {/* Downloads Panel */}
      <section className="space-y-3 border-t border-white/[0.06] pt-6">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <h2 className="text-lg font-semibold tracking-tight text-white">
              Descargas
            </h2>
            {hasActiveJobs && (
              <span className="inline-flex items-center gap-1.5 rounded-full border border-sky-400/20 bg-sky-400/10 px-2 py-0.5 text-[10.5px] font-medium text-sky-300">
                <span className="h-1.5 w-1.5 rounded-full bg-sky-400 animate-pulse" />
                En vivo
              </span>
            )}
          </div>
          <button
            onClick={() => fetchJobs(false)}
            disabled={loadingJobs}
            className="flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.04] px-2.5 py-1 text-[11px] text-white/60 transition hover:bg-white/[0.1] hover:text-white disabled:opacity-40"
          >
            <RefreshCw
              className={`h-3 w-3 ${loadingJobs ? "animate-spin" : ""}`}
            />
            Actualizar
          </button>
        </div>

        {jobsError && (
          <div className="flex items-center gap-2 rounded-xl border border-amber-500/25 bg-amber-500/10 px-4 py-2.5 text-xs text-amber-200">
            <AlertCircle className="h-4 w-4 shrink-0" />
            <span>{jobsError}</span>
          </div>
        )}

        {jobs.length === 0 && !jobsError ? (
          <div className="rounded-2xl border border-white/[0.06] bg-white/[0.02] p-8 text-center text-xs text-white/40">
            No hay descargas activas ni recientes. Busca arriba para pedir tu primera canción o álbum.
          </div>
        ) : (
          <div className="space-y-2.5">
            {jobs.map((job) => {
              const meta = STATUS_META[job.status] || {
                label: job.status,
                color: "text-white/60",
              };
              const isActive = ACTIVE_STATUSES.has(job.status);
              const pct = Math.min(100, Math.max(0, Math.round(job.progress || 0)));
              const etaLabel =
                job.status === "downloading" ? formatEta(job.etaSec) : null;
              return (
                <div
                  key={job.jobId}
                  className="flex items-center gap-3.5 rounded-2xl border border-white/[0.06] bg-[#14141B]/80 p-3"
                >
                  <div className="h-12 w-12 shrink-0">
                    <RemoteCover url={job.coverUrl} alt={job.title} />
                  </div>
                  <div className="min-w-0 flex-1 space-y-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <div className="min-w-0">
                        <span className="truncate text-sm font-medium text-white block">
                          {job.title}
                        </span>
                        <button
                          type="button"
                          onClick={() => handleSearchArtistAlbums(job.artist)}
                          className="truncate text-xs text-white/45 hover:text-white/80 hover:underline block text-left"
                        >
                          {job.artist}
                        </button>
                      </div>
                      <div className="flex items-center gap-2 shrink-0">
                        <span
                          className={`text-xs font-medium tabular-nums ${meta.color}`}
                        >
                          {meta.label}
                          {job.status === "downloading" ? ` · ${pct}%` : ""}
                        </span>
                        {job.status === "downloading" &&
                          (job.speedBytesSec > 0 || etaLabel) && (
                            <span className="text-[11px] text-white/45 tabular-nums">
                              {job.speedBytesSec > 0
                                ? `${formatBytes(job.speedBytesSec)}/s`
                                : ""}
                              {job.speedBytesSec > 0 && etaLabel ? " · " : ""}
                              {etaLabel || ""}
                            </span>
                          )}
                        {job.retryCount > 0 && (
                          <span className="rounded bg-white/[0.07] px-1.5 py-0.5 text-[10px] text-white/50 tabular-nums">
                            reintento {job.retryCount}
                          </span>
                        )}
                      </div>
                    </div>

                    {isActive && (
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                        <div
                          className="h-full rounded-full transition-[width] duration-300"
                          style={{
                            width: `${job.status === "searching" ? 18 : job.status === "tagging" ? 95 : Math.max(8, pct)}%`,
                            backgroundColor: "rgb(var(--accent-rgb))",
                          }}
                        />
                      </div>
                    )}

                    {job.status === "error" && job.errorMsg && (
                      <div className="text-[11px] text-red-300/90 truncate">
                        {job.errorMsg}
                      </div>
                    )}
                  </div>

                  <button
                    onClick={() => handleDeleteJob(job.jobId)}
                    title={isActive ? "Cancelar descarga" : "Limpiar"}
                    className="rounded-lg p-2 text-white/40 transition hover:bg-white/[0.08] hover:text-red-300"
                  >
                    <Trash2 className="h-4 w-4" />
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Album Tracklist Modal (rendered in body portal so always viewport-centered) */}
      {selectedAlbum &&
        createPortal(
          <div
            onClick={() => setSelectedAlbum(null)}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm overscroll-contain"
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="flex max-h-[82vh] w-full max-w-[640px] flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#14141B] shadow-2xl animate-fade-in"
            >
              {/* Modal Header */}
              <div className="flex shrink-0 items-start gap-4 border-b border-white/[0.06] p-5">
                <div className="h-24 w-24 shrink-0 shadow-lg">
                  <RemoteCover
                    url={selectedAlbum.coverUrl}
                    alt={selectedAlbum.title}
                  />
                </div>
                <div className="min-w-0 flex-1 space-y-1">
                  <div className="text-[10.5px] font-semibold uppercase tracking-widest text-white/40">
                    Álbum
                  </div>
                  <h3 className="truncate text-xl font-bold text-white">
                    {selectedAlbum.title}
                  </h3>
                  <p className="truncate text-xs text-white/55 tabular-nums">
                    <button
                      type="button"
                      onClick={() => handleSearchArtistAlbums(selectedAlbum.artist)}
                      className="hover:text-white hover:underline"
                      title={`Ver todos los álbumes de ${selectedAlbum.artist}`}
                    >
                      {selectedAlbum.artist}
                    </button>
                    {typeof selectedAlbum.year === "number"
                      ? ` · ${selectedAlbum.year}`
                      : ""}
                    {albumTracks.length > 0
                      ? ` · ${albumTracks.length} pistas`
                      : ""}
                  </p>
                  <div className="pt-2">
                    {renderActionBadge({ ...selectedAlbum, type: "album" }, true)}
                  </div>
                </div>
                <button
                  onClick={() => setSelectedAlbum(null)}
                  className="rounded-lg p-1.5 text-white/45 transition hover:bg-white/10 hover:text-white"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>

              {/* Tracks List */}
              <div className="flex-1 overflow-y-auto overscroll-contain p-3">
                {loadingTracks ? (
                  <div className="flex items-center justify-center gap-2 py-12 text-xs text-white/45">
                    <Loader2 className="h-4 w-4 animate-spin" />
                    Cargando pistas…
                  </div>
                ) : tracksError ? (
                  <div className="m-2 flex items-center gap-2 rounded-xl border border-red-500/25 bg-red-500/10 px-4 py-3 text-xs text-red-200">
                    <AlertCircle className="h-4 w-4 shrink-0" />
                    <span>{tracksError}</span>
                  </div>
                ) : albumTracks.length === 0 ? (
                  <div className="py-10 text-center text-xs text-white/40">
                    No se encontraron pistas para este álbum.
                  </div>
                ) : (
                  <div className="space-y-0.5">
                    {albumTracks.map((track, idx) => (
                      <div
                        key={track.id}
                        className="flex items-center gap-3 rounded-xl px-3 py-2 transition hover:bg-white/[0.05]"
                      >
                        <span className="w-6 text-center text-xs tabular-nums text-white/35">
                          {idx + 1}
                        </span>
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-sm font-medium text-white/95">
                            {track.title}
                          </div>
                          <button
                            type="button"
                            onClick={() => handleSearchArtistAlbums(track.artist)}
                            className="truncate text-[11px] text-white/45 hover:text-white/80 hover:underline text-left"
                          >
                            {track.artist}
                          </button>
                        </div>
                        <span className="text-xs tabular-nums text-white/40 pr-1">
                          {track.durationSec > 0
                            ? formatDuration(track.durationSec)
                            : "—"}
                        </span>
                        {renderActionBadge({ ...track, type: "track" })}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          </div>,
          document.body
        )}

      {/* Safe Replacement Confirmation Modal (body portal) */}
      {replaceTarget &&
        createPortal(
          <div
            onClick={() => setReplaceTarget(null)}
            className="fixed inset-0 z-[60] flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm overscroll-contain"
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-[420px] rounded-2xl border border-white/10 bg-[#14141B] p-5 shadow-2xl space-y-4 animate-fade-in"
            >
              <div className="flex items-start justify-between gap-3">
                <div>
                  <h4 className="text-sm font-semibold text-white">
                    ¿Reemplazar en el servidor?
                  </h4>
                  <p className="mt-1 text-xs text-white/55 leading-relaxed">
                    <span className="font-semibold text-white">
                      {replaceTarget.title}
                    </span>{" "}
                    de {replaceTarget.artist} ya está en tu biblioteca. Si
                    continúas, se volverá a descargar y reemplazará el archivo
                    existente de forma segura.
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => setReplaceTarget(null)}
                  className="rounded-lg p-1 text-white/40 hover:bg-white/10 hover:text-white"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>

              {replaceTarget.libraryPath && (
                <div className="rounded-xl border border-white/[0.06] bg-[#0B0B0F] px-3 py-2 text-[10.5px] font-mono text-white/45 break-all">
                  {replaceTarget.libraryPath}
                </div>
              )}

              <div className="flex items-center justify-end gap-2 pt-1">
                <button
                  type="button"
                  onClick={() => setReplaceTarget(null)}
                  className="rounded-xl border border-white/[0.08] bg-white/[0.05] px-4 py-2 text-xs font-medium text-white/75 transition hover:bg-white/[0.1]"
                >
                  Cancelar
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const target = replaceTarget;
                    setReplaceTarget(null);
                    await handleRequest(target, {
                      replace: true,
                      replacePath: target.libraryPath || undefined,
                    });
                  }}
                  className="flex items-center gap-1.5 rounded-xl bg-emerald-500 px-4 py-2 text-xs font-semibold text-[#0B0B0F] transition hover:bg-emerald-400"
                >
                  <Download className="h-3.5 w-3.5" />
                  Reemplazar
                </button>
              </div>
            </div>
          </div>,
          document.body
        )}
    </div>
  );
}
