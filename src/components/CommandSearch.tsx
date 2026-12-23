import { useEffect, useRef, useState } from "react";
import { Disc3, Loader2, Mic, Music2, Search, X } from "lucide-react";
import { api } from "../api";
import type { SearchResults, Song } from "../types";
import { formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

interface CommandSearchProps {
  browse: (type:"downloads"|"request", query?: string) => void;
  onClose: () => void;
  onPlaySong: (songs: Song[], idx: number) => void;
  onOpenAlbum: (albumId: string) => void;
  onOpenArtist: (artistId: string) => void;
}

export function CommandSearch({
  browse, onClose,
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
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    inputRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  useEffect(() => {
    const q = query.trim();
    if (!q) {
      setResults({ songs: [], albums: [], artists: [] });
      setLoading(false);
      return;
    }
    setLoading(true);
    let active = true;
    const timer = setTimeout(async () => {
      const [remote, local] = await Promise.all([
        api.searchLibrary(q).catch(() => ({songs:[], albums:[], artists:[]})),
        api.listDownloads().catch(() => [])
      ]);
      if (!active) return;
      const songs = local.map(t => t.song).filter(s =>
        [s.title,s.album,s.artist].join(" ").toLowerCase().includes(q.toLowerCase()));
      const ids = new Set(songs.map(s => s.id));
      setResults({...remote,songs:[...songs,...remote.songs.filter(s => !ids.has(s.id))]});
      setLoading(false);
    },180);
    return () => { active=false; clearTimeout(timer); };
  }, [query]);

  const hasResults =
    results.songs.length > 0 ||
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
          <div className="flex flex-wrap gap-4 break-all px-4 py-3 text-sm">
            <button onClick={() => browse("downloads")}>Descargas</button>
            <button onClick={() => browse("request",query.trim())}>{query.trim() ? "Pedir “"+query.trim()+"”" : "Pedir música"}</button>
          </div>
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
                    <Music2 className="h-3 w-3" /> Canciones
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
