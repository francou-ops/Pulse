import { useEffect, useRef, useState } from "react";
import { Clock3, Disc3, Loader2, Mic, Music2, Search, X } from "lucide-react";
import { api } from "../api";
import type { MusicReqJob, MusicReqSearchItem, SearchResults, Song } from "../types";
import { formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

const HISTORY_LIMIT = 8;
const EMPTY_RESULTS: SearchResults = { songs: [], albums: [], artists: [] };
const JOB_LABELS: Record<MusicReqJob["status"], string> = {
  searching: "Buscando",
  downloading: "Descargando",
  tagging: "Preparando",
  done: "Importada · buscando en tu biblioteca",
  error: "No se pudo descargar",
};

function normalize(value: string) {
  return value.normalize("NFKD").replace(/\p{M}/gu, "").trim().toLowerCase();
}

function matchKey(item: { title: string; artist: string }) {
  return normalize(item.title) + "\0" + normalize(item.artist);
}

function loadHistory(key: string): string[] {
  try {
    const data: unknown = JSON.parse(localStorage.getItem(key) || "[]");
    return Array.isArray(data) ? data.filter((q): q is string => typeof q === "string").slice(0, HISTORY_LIMIT) : [];
  } catch { return []; }
}

interface CommandSearchProps {
  canRequest: boolean;
  historyKey: string;
  onJobCompleted: () => void;
  onClose: () => void;
  onPlaySong: (songs: Song[], idx: number) => void;
  onOpenAlbum: (albumId: string) => void;
  onOpenArtist: (artistId: string) => void;
}

export function CommandSearch({
  canRequest, historyKey, onJobCompleted, onClose,
  onPlaySong,
  onOpenAlbum,
  onOpenArtist,
}: CommandSearchProps) {
  const [history, setHistory] = useState(() => loadHistory(historyKey));
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [results, setResults] = useState<SearchResults>({
    songs: [],
    albums: [],
    artists: [],
  });
  const [catalog, setCatalog] = useState<MusicReqSearchItem[]>([]);
  const [catalogError, setCatalogError] = useState("");
  const pendingVisibility = useRef(new Map<string, number>());
  const preferredJob = useRef(new Map<string, string>());
  const [jobs, setJobs] = useState<MusicReqJob[]>([]);
  const [jobsError, setJobsError] = useState(false);
  const [sending, setSending] = useState<Set<string>>(() => new Set());
  const [requestError, setRequestError] = useState("");
  const [searchRevision, setSearchRevision] = useState(0);

  function updateHistory(next: string[]) {
    setHistory(next);
    try {
      if (next.length) localStorage.setItem(historyKey, JSON.stringify(next));
      else localStorage.removeItem(historyKey);
    } catch { /* Private storage may be unavailable. */ }
  }

  function remember(search = query) {
    const term = search.trim();
    if (term) updateHistory([term, ...history.filter(entry => normalize(entry) !== normalize(term))].slice(0, HISTORY_LIMIT));
  }

  useEffect(() => {
    if (!canRequest) return;
    let active = true;
    let pending = false;
    let doneIds: Set<string> | null = null;
    async function refresh() {
      if (pending) return;
      pending = true;
      try {
        const list = await api.musicReqJobs();
        if (!active) return;
        const done = new Set(list.filter(job => job.status === "done").map(job => job.jobId));
        if (doneIds && [...done].some(id => !doneIds?.has(id))) {
          setSearchRevision(revision => revision + 1);
          onJobCompleted();
        }
        doneIds = done;
        const received = new Set(list.map(job => job.jobId));
        for (const [id, expires] of pendingVisibility.current) {
          if (received.has(id) || expires < Date.now()) pendingVisibility.current.delete(id);
        }
        // The POST may be newer than the snapshot returned by GET.
        const acceptedIds = new Set(pendingVisibility.current.keys());
        setJobs(previous => [...previous.filter(job => acceptedIds.has(job.jobId)), ...list]);
        setJobsError(false);
      } catch {
        if (active) setJobsError(true);
      } finally { pending = false; }
    }
    void refresh();
    const timer = window.setInterval(refresh, 2200);
    return () => { active = false; window.clearInterval(timer); };
  }, [canRequest, onJobCompleted]);

  async function request(item: MusicReqSearchItem) {
    if (sending.has(item.id)) return;
    remember();
    setRequestError("");
    setSending(current => new Set(current).add(item.id));
    try {
      const { type, title, artist, album, year, durationSec, coverUrl } = item;
      const { jobId, status } = await api.musicReqRequest({ type, title, artist, album, year, durationSec, coverUrl });
      if (!jobId) throw new Error("El servidor no devolvió un identificador para la solicitud.");
      preferredJob.current.set(matchKey(item), jobId);
      pendingVisibility.current.set(jobId, Date.now() + 20_000);
      const state = Object.prototype.hasOwnProperty.call(JOB_LABELS, status) ? status as MusicReqJob["status"] : "searching";
      setJobs(current => current.some(job => job.jobId === jobId) ? current : [{
        jobId, title, artist, coverUrl, status: state, progress: 0, speedBytesSec: 0, etaSec: null,
        errorMsg: null, retryCount: 0,
      }, ...current]);
      if (state === "done") {
        setSearchRevision(revision => revision + 1);
        onJobCompleted();
      }
    } catch (error) {
      setRequestError(String(error));
    } finally {
      setSending(current => {
        const next = new Set(current);
        next.delete(item.id);
        return next;
      });
    }
  }
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (matchMedia("(pointer: fine)").matches && !/Android/i.test(navigator.userAgent)) inputRef.current?.focus();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { remember(); onClose(); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, query, history]);

  useEffect(() => {
    const q = query.trim();
    setCatalog([]);
    setResults(EMPTY_RESULTS);
    setCatalogError("");
    if (!q) {
      setResults(EMPTY_RESULTS);
      setLoading(false);
      return;
    }
    setLoading(true);
    let active = true;
    const timer = setTimeout(async () => {
      const external = canRequest
        ? api.musicReqSearch(q, "track").catch(() => null)
        : Promise.resolve([]);
      const [remote, local] = await Promise.all([
        api.searchLibrary(q).catch(() => null),
        api.listDownloads().catch(() => []),
      ]);
      if (!active) return;
      const downloaded = local.map(track => track.song).filter(song =>
        normalize([song.title, song.album, song.artist].join(" ")).includes(normalize(q)));
      const ids = new Set(downloaded.map(song => song.id));
      const songs = [...downloaded, ...(remote?.songs ?? []).filter(song => !ids.has(song.id))];
      setResults({ ...(remote ?? EMPTY_RESULTS), songs });
      const items = await external;
      if (!active) return;
      const existing = new Set(songs.map(matchKey));
      setCatalog(remote ? (items ?? []).filter(item => !item.inLibrary && !existing.has(matchKey(item))) : []);
      if (!remote) setCatalogError("No se pudo verificar la biblioteca. Las copias offline siguen disponibles.");
      else if (items === null) setCatalogError("No se pudo consultar el catálogo de solicitudes.");
      setLoading(false);
    },180);
    return () => { active=false; clearTimeout(timer); };
  }, [query, canRequest, searchRevision]);

  const songsByKey = new Map(results.songs.map((song, index) => [matchKey(song), index]));
  const jobsByKey = new Map<string, MusicReqJob>();
  for (const job of jobs) {
    const key = matchKey(job);
    const existing = jobsByKey.get(key);
    const preferred = preferredJob.current.get(key);
    if (!existing || job.jobId === preferred ||
        (existing.jobId !== preferred && ["done", "error"].includes(existing.status) && !["done", "error"].includes(job.status))) {
      jobsByKey.set(key, job);
    }
  }
  const visibleJobs = [...jobsByKey.values()].sort((a, b) =>
    Number(["done", "error"].includes(a.status)) - Number(["done", "error"].includes(b.status))
  ).slice(0, 5);
  const available = catalog.filter(item => !jobsByKey.has(matchKey(item)) || jobsByKey.get(matchKey(item))?.status === "error");
  const hasResults =
    catalog.length > 0 || results.songs.length > 0 ||
    results.albums.length > 0 ||
    results.artists.length > 0;

  return (
    <div
      onClick={() => { remember(); onClose(); }}
      className="fixed inset-0 z-40 flex items-start justify-center bg-black/65 pt-[10vh] px-4 backdrop-blur-sm animate-fade-in"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        role="dialog" aria-modal="true" aria-label="Buscar"
        className="w-full max-w-[600px] overflow-hidden rounded-2xl border border-white/10 bg-[#14141B]/95 shadow-2xl backdrop-blur-2xl"
      >
        <div className="flex items-center gap-3 border-b border-white/[0.06] px-4 py-3.5">
          {loading ? (
            <Loader2 className="h-4 w-4 animate-spin text-white/45" />
          ) : (
            <Search className="h-4 w-4 text-white/45" />
          )}
          <input
            ref={inputRef}
            aria-label="Buscar canciones, álbumes o artistas"
            onKeyDown={event => { if (event.key === "Enter") remember(); }}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Buscar canciones, álbumes o artistas…"
            className="min-w-0 flex-1 bg-transparent text-sm text-white placeholder:text-white/30 outline-none"
          />
          <button
            onClick={() => { remember(); onClose(); }}
            aria-label="Cerrar búsqueda"
            className="rounded-lg p-1 text-white/40 hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="max-h-[60vh] overflow-y-auto p-3">
          {catalogError && <p role="status" className="px-3 py-2 text-xs text-white/60">{catalogError}</p>}
          {requestError && <p role="alert" className="px-3 py-2 text-xs text-rose-300">{requestError}</p>}
          {canRequest && jobsError && <p role="status" className="px-3 py-2 text-xs text-amber-200">El progreso no está disponible. Pulse volverá a consultar.</p>}
          {!query.trim() ? (
            history.length ? (
              <section className="mb-3">
                <div className="flex items-center justify-between px-2">
                  <h3 className="text-xs font-semibold text-white/65">Búsquedas recientes</h3>
                  <button type="button" onClick={() => updateHistory([])} className="min-h-10 px-2 text-xs text-white/60">Borrar todo</button>
                </div>
                {history.map(term => (
                  <div key={term} className="flex items-center rounded-lg hover:bg-white/5">
                    <button type="button" onClick={() => { remember(term); setQuery(term); }}
                      className="flex min-h-11 min-w-0 flex-1 items-center gap-2 px-2 text-left text-sm">
                      <Clock3 size={15} className="shrink-0 text-white/40"/><span className="truncate">{term}</span>
                    </button>
                    <button type="button" aria-label={`Borrar búsqueda ${term}`} className="grid h-11 w-11 place-items-center text-white/45"
                      onClick={() => updateHistory(history.filter(entry => entry !== term))}><X size={15}/></button>
                  </div>
                ))}
              </section>
            ) : <p className="px-2 py-4 text-sm text-white/45">Tus búsquedas recientes aparecerán aquí.</p>
          ) : !hasResults && !loading ? (
            <div className="py-10 text-center text-xs text-white/40">
              Sin resultados para “{query}”.
            </div>
          ) : (
            <div className="space-y-4">
              {results.songs.length > 0 && (
                <div>
                  <div className="mb-1.5 flex items-center gap-1.5 px-2 text-[11px] font-semibold uppercase tracking-wider text-white/35">
                    <Music2 className="h-3 w-3" /> En tu biblioteca
                  </div>
                  <div className="space-y-0.5">
                    {results.songs.map((song, idx) => (
                      <button
                        key={song.id}
                        onClick={() => {
                          remember();
                          onPlaySong(results.songs, idx);
                          onClose();
                        }}
                        className="flex w-full items-center gap-3 rounded-xl px-2 py-1.5 text-left transition hover:bg-white/[0.07]"
                      >
                        <CoverArt
                          coverId={song.coverArt}
                          alt={song.title}
                          size={120}
                          rounded="rounded-md"
                          className="h-9 w-9 shrink-0"
                        />
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-xs font-medium text-white">
                            {song.title}
                          </div>
                          <div className="truncate text-[11px] text-white/45">
                            {song.artist} · {song.album}
                          </div>
                        </div>
                        <span className="text-[11px] tabular-nums text-white/35">
                          {formatDuration(song.duration)}
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
              )}
              {available.length > 0 && (
                <section className="space-y-1">
                  <h3 className="px-2 text-xs font-semibold text-white/50">Disponibles para descargar</h3>
                  {available.map(item => (
                    <div key={item.id} className="flex items-center gap-3 rounded-xl bg-white/[0.04] px-3 py-2">
                      <Music2 className="h-4 w-4 shrink-0 text-white/40" />
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-sm">{item.title}</div>
                        <div className="truncate text-xs text-white/55">{item.artist}</div>
                      </div>
                      <button type="button" disabled={sending.has(item.id)}
                        onClick={() => void request(item)}
                        className="min-h-10 shrink-0 rounded-full bg-white/10 px-3 text-xs font-medium disabled:opacity-60">
                        {sending.has(item.id) ? "Enviando…" : jobsByKey.get(matchKey(item))?.status === "error" ? "Reintentar" : "Solicitar"}
                      </button>
                    </div>
                  ))}
                </section>
              )}
              {results.artists.length > 0 && (
                <div>
                  <div className="mb-1.5 flex items-center gap-1.5 px-2 text-[11px] font-semibold uppercase tracking-wider text-white/35">
                    <Mic className="h-3 w-3" /> Artistas
                  </div>
                  <div className="grid grid-cols-2 gap-1">
                    {results.artists.map((artist) => (
                      <button
                        key={artist.id}
                        onClick={() => {
                          remember();
                          onOpenArtist(artist.id);
                          onClose();
                        }}
                        className="flex items-center gap-2.5 rounded-xl p-2 text-left transition hover:bg-white/[0.07]"
                      >
                        <CoverArt
                          coverId={artist.coverArt}
                          alt={artist.name}
                          size={120}
                          rounded="rounded-full"
                          className="h-9 w-9 shrink-0"
                        />
                        <div className="min-w-0">
                          <div className="truncate text-xs font-medium text-white">
                            {artist.name}
                          </div>
                          <div className="text-[11px] text-white/40">
                            {artist.albumCount} álbumes
                          </div>
                        </div>
                      </button>
                    ))}
                  </div>
                </div>
              )}

              {results.albums.length > 0 && (
                <div>
                  <div className="mb-1.5 flex items-center gap-1.5 px-2 text-[11px] font-semibold uppercase tracking-wider text-white/35">
                    <Disc3 className="h-3 w-3" /> Álbumes
                  </div>
                  <div className="grid grid-cols-2 gap-1">
                    {results.albums.map((album) => (
                      <button
                        key={album.id}
                        onClick={() => {
                          remember();
                          onOpenAlbum(album.id);
                          onClose();
                        }}
                        className="flex items-center gap-2.5 rounded-xl p-2 text-left transition hover:bg-white/[0.07]"
                      >
                        <CoverArt
                          coverId={album.coverArt}
                          alt={album.name}
                          size={120}
                          rounded="rounded-lg"
                          className="h-10 w-10 shrink-0"
                        />
                        <div className="min-w-0">
                          <div className="truncate text-xs font-medium text-white">
                            {album.name}
                          </div>
                          <div className="truncate text-[11px] text-white/40">
                            {album.artist}
                            {album.year ? ` · ${album.year}` : ""}
                          </div>
                        </div>
                      </button>
                    ))}
                  </div>
                </div>
              )}

            </div>
          )}
          {canRequest && visibleJobs.length > 0 && (
            <section aria-label="Solicitudes" className="mt-4 space-y-2 border-t border-white/10 px-2 pt-3">
              <h3 className="text-xs font-semibold text-white/65">Solicitudes</h3>
              {visibleJobs.map(job => {
                const percent = Math.max(0, Math.min(100, Math.round(job.progress || 0)));
                const playable = songsByKey.get(matchKey(job));
                const label = job.status === "done" && playable !== undefined ? "En tu biblioteca" : JOB_LABELS[job.status] || "Solicitada";
                return (
                  <div key={job.jobId} className="rounded-xl bg-white/[0.05] p-3 text-xs">
                    <div className="flex items-center justify-between gap-2">
                      <div className="min-w-0">
                        <p className="truncate font-medium text-white">{job.title}</p>
                        <p className="truncate text-white/50">{job.artist}</p>
                      </div>
                      {job.status === "done" && playable !== undefined && (
                        <button type="button" className="rounded-lg bg-white/10 px-2 py-2" onClick={() => {
                          remember();
                          onPlaySong(results.songs, playable);
                          onClose();
                        }}>Reproducir</button>
                      )}
                    </div>
                    <p className={job.status === "error" ? "mt-1 text-rose-300" : "mt-1 text-white/65"}>
                      {label}{job.status === "downloading" && ` · ${percent}%`}
                    </p>
                    {job.status === "downloading" && <progress aria-label={`Progreso de ${job.title}`} className="mt-1 h-1.5 w-full accent-[rgb(var(--accent-rgb))]" max={100} value={percent}/>}
                    {job.status === "error" && job.errorMsg && <p className="mt-1 break-words text-rose-200/85">{job.errorMsg}</p>}
                  </div>
                );
              })}
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
