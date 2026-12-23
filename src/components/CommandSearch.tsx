import { useEffect, useRef, useState } from "react";
import { Disc3, Loader2, Mic, Music2, Search, X } from "lucide-react";
import { api } from "../api";
import type { MusicReqSearchItem, SearchResults, Song } from "../types";
import { formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

interface CommandSearchProps {
  canRequest: boolean;
  onClose: () => void;
  onPlaySong: (songs: Song[], idx: number) => void;
  onOpenAlbum: (albumId: string) => void;
  onOpenArtist: (artistId: string) => void;
}

export function CommandSearch({
  canRequest, onClose,
  onPlaySong,
  onOpenAlbum,
  onOpenArtist,
}: CommandSearchProps) {
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [results, setResults] = useState<SearchResults>({
    songs: [],
    albums: [],
    artists: [],
  });
  const [catalog, setCatalog] = useState<MusicReqSearchItem[]>([]);
  const [catalogError, setCatalogError] = useState("");
  const [requests, setRequests] = useState<Record<string, "pending" | "sent">>({});
  const [requestError, setRequestError] = useState("");
  async function request(item: MusicReqSearchItem) {
    setRequestError("");
    setRequests(current => ({...current, [item.id]: "pending"}));
    try {
      const { type, title, artist, album, year, durationSec, coverUrl } = item;
      await api.musicReqRequest({ type, title, artist, album, year, durationSec, coverUrl });
      setRequests(current => ({...current, [item.id]: "sent"}));
    } catch (error) {
      setRequests(current => {
        const next = {...current};
        delete next[item.id];
        return next;
      });
      setRequestError(String(error));
    }
  }
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (matchMedia("(pointer: fine)").matches && !/Android/i.test(navigator.userAgent)) inputRef.current?.focus();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  useEffect(() => {
    const q = query.trim();
    setCatalog([]);
    setCatalogError("");
    if (!q) {
      setResults({ songs: [], albums: [], artists: [] });
      setLoading(false);
      return;
    }
    setLoading(true);
    let active = true;
    const timer = setTimeout(async () => {
      const [remote, local, external] = await Promise.all([
        api.searchLibrary(q).catch(() => ({songs:[], albums:[], artists:[]})),
        api.listDownloads().catch(() => []),
        canRequest ? api.musicReqSearch(q, "track").catch(() => null) : Promise.resolve([])
      ]);
      if (!active) return;
      const songs = local.map(t => t.song).filter(s =>
        [s.title,s.album,s.artist].join(" ").toLowerCase().includes(q.toLowerCase()));
      const ids = new Set(songs.map(s => s.id));
      setResults({...remote,songs:[...songs,...remote.songs.filter(s => !ids.has(s.id))]});
      const normalize = (value: string) => value.normalize("NFKD").replace(/\p{M}/gu, "").trim().toLowerCase();
      const matchKey = (value: {title: string; artist: string}) => normalize(value.title) + "\0" + normalize(value.artist);
      const existing = new Set([...songs, ...remote.songs].map(matchKey));
      setCatalog((external ?? []).filter(item => !item.inLibrary && !existing.has(matchKey(item))));
      if (external === null) setCatalogError("No se pudo consultar el catálogo de descargas.");
      setLoading(false);
    },180);
    return () => { active=false; clearTimeout(timer); };
  }, [query, canRequest]);

  const hasResults =
    catalog.length > 0 || results.songs.length > 0 ||
    results.albums.length > 0 ||
    results.artists.length > 0;

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-40 flex items-start justify-center bg-black/65 pt-[10vh] px-4 backdrop-blur-sm animate-fade-in"
    >
      <div
        onClick={(e) => e.stopPropagation()}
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
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Buscar canciones, álbumes o artistas…"
            className="min-w-0 flex-1 bg-transparent text-sm text-white placeholder:text-white/30 outline-none"
          />
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-white/40 hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="max-h-[60vh] overflow-y-auto p-3">
          {catalogError && <p role="status" className="px-3 py-2 text-xs text-white/60">{catalogError}</p>}
          {requestError && <p role="alert" className="px-3 py-2 text-xs text-rose-300">{requestError}</p>}
          {!query.trim() ? (
            <div className="py-10 text-center text-xs text-white/35">
              Escribe para buscar instantáneamente en tu biblioteca Navidrome.
            </div>
          ) : !hasResults && !loading ? (
            <div className="py-10 text-center text-xs text-white/40">
              Sin resultados para “{query}”.
            </div>
          ) : (
            <div className="space-y-4">
              {catalog.length > 0 && (
                <section className="space-y-1">
                  <h3 className="px-2 text-xs font-semibold text-white/50">Disponibles para descargar</h3>
                  {catalog.map(item => (
                    <div key={item.id} className="flex items-center gap-3 rounded-xl bg-white/[0.04] px-3 py-2">
                      <Music2 className="h-4 w-4 shrink-0 text-white/40" />
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-sm">{item.title}</div>
                        <div className="truncate text-xs text-white/55">{item.artist}</div>
                      </div>
                      <button type="button" disabled={Boolean(requests[item.id])}
                        onClick={() => void request(item)}
                        className="min-h-10 shrink-0 rounded-full bg-white/10 px-3 text-xs font-medium disabled:opacity-60">
                        {requests[item.id] === "sent" ? "Solicitada" : requests[item.id] === "pending" ? "Enviando…" : "Descargar"}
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
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
