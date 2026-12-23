import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ChevronLeft,
  Disc3,
  Download,
  Heart,
  Home,
  ListMusic,
  Loader2,
  Mic,
  PanelLeftClose,
  PanelLeftOpen,
  Play,
  RefreshCw,
  Search,
  Settings,
  Shuffle,
} from "lucide-react";
import { api } from "./api";
import { CommandSearch } from "./components/CommandSearch";
import { CoverArt } from "./components/CoverArt";
import { LyricsOverlay } from "./components/LyricsOverlay";
import { Onboarding } from "./components/Onboarding";
import { PlayerBar } from "./components/PlayerBar";
import { QueueDrawer } from "./components/QueueDrawer";
import { RequestView } from "./components/RequestView";
import { SettingsModal } from "./components/SettingsModal";
import { SongRow } from "./components/SongRow";
import type {
  Album,
  AlbumDetail,
  AppConfig,
  Artist,
  ArtistDetail,
  ConnectionStatus,
  HomeData,
  PlaybackState,
  Playlist,
  PlaylistDetail,
  RepeatMode,
  Song,
  StarredData,
} from "./types";
import { totalDurationLabel } from "./utils";

type ViewState =
  | { type: "home" }
  | { type: "albums" }
  | { type: "album"; id: string }
  | { type: "artists" }
  | { type: "artist"; id: string }
  | { type: "favorites" }
  | { type: "playlists" }
  | { type: "playlist"; id: string }
  | { type: "request" };

const INITIAL_PLAYBACK: PlaybackState = {
  currentSong: null,
  queue: [],
  queueIndex: 0,
  isPlaying: false,
  isLoading: false,
  positionSecs: 0,
  durationSecs: 0,
  volume: 0.8,
  shuffle: false,
  repeat: "off",
  error: null,
  qualityLabel: "Original",
};

export function App() {
  const [booting, setBooting] = useState(true);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [connection, setConnection] = useState<ConnectionStatus | null>(null);

  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [view, setView] = useState<ViewState>({ type: "home" });
  const [history, setHistory] = useState<ViewState[]>([]);

  const [playback, setPlayback] = useState<PlaybackState>(INITIAL_PLAYBACK);
  const [showLyrics, setShowLyrics] = useState(false);
  const [showQueue, setShowQueue] = useState(false);
  const [showSearch, setShowSearch] = useState(false);
  const [showSettings, setShowSettings] = useState(false);

  // Cached view data
  const [home, setHome] = useState<HomeData | null>(null);
  const [albums, setAlbums] = useState<Album[]>([]);
  const [artists, setArtists] = useState<Artist[]>([]);
  const [playlists, setPlaylists] = useState<Playlist[]>([]);
  const [starred, setStarred] = useState<StarredData | null>(null);
  const [albumDetail, setAlbumDetail] = useState<AlbumDetail | null>(null);
  const [artistDetail, setArtistDetail] = useState<ArtistDetail | null>(null);
  const [playlistDetail, setPlaylistDetail] = useState<PlaylistDetail | null>(
    null
  );
  const [viewLoading, setViewLoading] = useState(false);
  const [viewError, setViewError] = useState<string | null>(null);
  const [syncing, setSyncing] = useState(false);

  const applyAccent = useCallback((rgb: string) => {
    document.documentElement.style.setProperty("--accent-rgb", rgb);
  }, []);

  // Boot: restore session from keyring & subscribe to playback events
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        const [cfg, status, pb] = await Promise.all([
          api.getConfig(),
          api.restoreSession(),
          api.getPlaybackState(),
        ]);
        setConfig(cfg);
        setConnection(status);
        setPlayback(pb);
      } catch (e) {
        setConnection({
          connected: false,
          serverUrl: null,
          username: null,
          serverVersion: null,
          error: String(e),
        });
      } finally {
        setBooting(false);
      }
      unlisten = await listen<PlaybackState>("pulse://playback", (event) => {
        setPlayback(event.payload);
      });
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Global keyboard shortcuts (Cmd/Ctrl+K search, Space play/pause)
  useEffect(() => {
    if (!connection?.connected) return;
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setShowSearch((prev) => !prev);
        return;
      }
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (
        e.code === "Space" &&
        tag !== "INPUT" &&
        tag !== "TEXTAREA" &&
        !showSearch &&
        !showSettings
      ) {
        e.preventDefault();
        api.togglePause();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [connection?.connected, showSearch, showSettings]);

  const navigate = useCallback(
    (next: ViewState) => {
      setHistory((prev) => [...prev.slice(-15), view]);
      setView(next);
      setShowLyrics(false);
    },
    [view]
  );

  const goBack = useCallback(() => {
    setHistory((prev) => {
      if (prev.length === 0) return prev;
      const last = prev[prev.length - 1];
      setView(last);
      return prev.slice(0, -1);
    });
  }, []);

  const loadViewData = useCallback(async (target: ViewState) => {
    setViewLoading(true);
    setViewError(null);
    try {
      switch (target.type) {
        case "home":
          setHome(await api.getHome());
          break;
        case "albums":
          setAlbums(await api.getAlbums("alphabeticalByName", 150, 0));
          break;
        case "album":
          setAlbumDetail(await api.getAlbum(target.id));
          break;
        case "artists":
          setArtists(await api.getArtists());
          break;
        case "artist":
          setArtistDetail(await api.getArtist(target.id));
          break;
        case "favorites":
          setStarred(await api.getStarred());
          break;
        case "playlists":
          setPlaylists(await api.getPlaylists());
          break;
        case "playlist":
          setPlaylistDetail(await api.getPlaylist(target.id));
          break;
        case "request":
          break;
      }
    } catch (err) {
      setViewError(typeof err === "string" ? err : String(err));
    } finally {
      setViewLoading(false);
    }
  }, []);

  useEffect(() => {
    if (connection?.connected && view.type !== "request") {
      loadViewData(view);
    }
  }, [connection?.connected, view, loadViewData]);

  const refreshLibraryAfterDownload = useCallback(async () => {
    try {
      await api.pingServer();
      const [h, a] = await Promise.all([
        api.getHome(),
        api.getAlbums("alphabeticalByName", 150, 0),
      ]);
      setHome(h);
      setAlbums(a);
    } catch {
      // Ignore transient network errors
    }
  }, []);

  async function handleSync() {
    setSyncing(true);
    try {
      await api.pingServer();
      await loadViewData(view);
    } catch (err) {
      setViewError(typeof err === "string" ? err : String(err));
    } finally {
      setSyncing(false);
    }
  }

  async function handlePlayAlbum(albumId: string) {
    try {
      const detail = await api.getAlbum(albumId);
      if (detail.songs.length > 0) {
        await api.playQueue(detail.songs, 0);
      }
    } catch (err) {
      setViewError(typeof err === "string" ? err : String(err));
    }
  }

  async function handleToggleStarSong(song: Song) {
    const nextStar = !song.starred;
    try {
      await api.toggleStar(song.id, "song", nextStar);
      if (albumDetail) {
        setAlbumDetail({
          ...albumDetail,
          songs: albumDetail.songs.map((s) =>
            s.id === song.id ? { ...s, starred: nextStar } : s
          ),
        });
      }
      if (playlistDetail) {
        setPlaylistDetail({
          ...playlistDetail,
          songs: playlistDetail.songs.map((s) =>
            s.id === song.id ? { ...s, starred: nextStar } : s
          ),
        });
      }
      if (starred) {
        setStarred({
          ...starred,
          songs: nextStar
            ? [{ ...song, starred: true }, ...starred.songs]
            : starred.songs.filter((s) => s.id !== song.id),
        });
      }
    } catch {
      // Ignore transient network errors
    }
  }

  async function handleLogout() {
    await api.logout();
    setShowSettings(false);
    setShowLyrics(false);
    setShowQueue(false);
    setHome(null);
    setAlbums([]);
    setArtists([]);
    setPlaylists([]);
    setStarred(null);
    setAlbumDetail(null);
    setArtistDetail(null);
    setPlaylistDetail(null);
    setConnection({
      connected: false,
      serverUrl: null,
      username: null,
      serverVersion: null,
      error: null,
    });
    const nextCfg = await api.getConfig();
    setConfig(nextCfg);
  }

  if (booting) {
    return (
      <div className="flex h-full w-full items-center justify-center bg-[#0B0B0F] text-white/40">
        <Loader2 className="h-6 w-6 animate-spin" />
      </div>
    );
  }

  if (!connection?.connected) {
    return (
      <Onboarding
        initialUrl={config?.serverUrl}
        initialUsername={config?.username}
        initialError={connection?.error}
        onConnected={async (status) => {
          setConnection(status);
          setConfig(await api.getConfig());
          setView({ type: "home" });
        }}
      />
    );
  }

  const navItems: {
    id: ViewState["type"];
    label: string;
    icon: typeof Home;
  }[] = [
    { id: "home", label: "Inicio", icon: Home },
    { id: "albums", label: "Álbumes", icon: Disc3 },
    { id: "artists", label: "Artistas", icon: Mic },
    { id: "favorites", label: "Favoritos", icon: Heart },
    { id: "playlists", label: "Playlists", icon: ListMusic },
    { id: "request", label: "Pedir", icon: Download },
  ];

  return (
    <div className="flex h-full w-full flex-col bg-[#0B0B0F] text-white overflow-hidden">
      <div className="relative flex flex-1 overflow-hidden">
        {/* Sidebar */}
        <aside
          className={`${
            sidebarOpen ? "w-[224px]" : "w-[68px]"
          } flex shrink-0 flex-col border-r border-white/[0.06] bg-[#0F0F15]/90 backdrop-blur-2xl transition-[width] duration-200 select-none`}
        >
          {/* macOS traffic lights clearance & drag strip */}
          <div
            data-tauri-drag-region
            className="flex h-11 shrink-0 items-center justify-end px-3 pt-2"
          >
            <button
              onClick={() => setSidebarOpen((p) => !p)}
              title={sidebarOpen ? "Colapsar sidebar" : "Expandir sidebar"}
              className="rounded-lg p-1.5 text-white/40 transition hover:bg-white/[0.07] hover:text-white"
            >
              {sidebarOpen ? (
                <PanelLeftClose className="h-4 w-4" />
              ) : (
                <PanelLeftOpen className="h-4 w-4" />
              )}
            </button>
          </div>

          {/* Search trigger */}
          <div className="px-3 pb-3">
            <button
              onClick={() => setShowSearch(true)}
              className={`flex w-full items-center gap-2.5 rounded-xl border border-white/[0.07] bg-white/[0.04] px-3 py-2 text-xs text-white/50 transition hover:bg-white/[0.08] hover:text-white ${
                !sidebarOpen ? "justify-center px-0" : ""
              }`}
            >
              <Search className="h-3.5 w-3.5 shrink-0" />
              {sidebarOpen && (
                <>
                  <span className="flex-1 text-left">Buscar</span>
                  <kbd className="rounded bg-white/[0.07] px-1.5 py-0.5 text-[10px] text-white/35">
                    ⌘K
                  </kbd>
                </>
              )}
            </button>
          </div>

          {/* Navigation */}
          <nav className="flex-1 space-y-1 px-2.5 overflow-y-auto">
            {sidebarOpen && (
              <div className="px-2.5 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-wider text-white/30">
                Biblioteca
              </div>
            )}
            {navItems.map((item) => {
              const Icon = item.icon;
              const active =
                view.type === item.id ||
                (item.id === "albums" && view.type === "album") ||
                (item.id === "artists" && view.type === "artist") ||
                (item.id === "playlists" && view.type === "playlist");
              return (
                <button
                  key={item.id}
                  onClick={() => navigate({ type: item.id } as ViewState)}
                  className={`flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-[13px] font-medium transition ${
                    active
                      ? "bg-white/[0.1] text-white"
                      : "text-white/55 hover:bg-white/[0.05] hover:text-white/90"
                  } ${!sidebarOpen ? "justify-center" : ""}`}
                >
                  <Icon
                    className="h-[17px] w-[17px] shrink-0"
                    style={
                      active ? { color: "rgb(var(--accent-rgb))" } : undefined
                    }
                  />
                  {sidebarOpen && <span className="truncate">{item.label}</span>}
                </button>
              );
            })}
          </nav>

          {/* Bottom status & settings */}
          <div className="border-t border-white/[0.06] p-3 space-y-2">
            {sidebarOpen && (
              <div className="flex items-center justify-between px-1.5">
                <div className="flex items-center gap-2 min-w-0">
                  <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.75)]" />
                  <span className="truncate text-[11px] text-white/45">
                    Navidrome conectado
                  </span>
                </div>
                <button
                  onClick={handleSync}
                  title="Sincronizar"
                  className="rounded-md p-1 text-white/40 transition hover:bg-white/[0.08] hover:text-white"
                >
                  <RefreshCw
                    className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`}
                  />
                </button>
              </div>
            )}
            <button
              onClick={() => setShowSettings(true)}
              className={`flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-xs font-medium text-white/55 transition hover:bg-white/[0.06] hover:text-white ${
                !sidebarOpen ? "justify-center" : ""
              }`}
            >
              <Settings className="h-4 w-4 shrink-0" />
              {sidebarOpen && <span>Ajustes</span>}
            </button>
          </div>
        </aside>

        {/* Main Content Area */}
        <main className="relative flex flex-1 flex-col overflow-hidden bg-[#0B0B0F]">
          <div className="dynamic-glow pointer-events-none absolute inset-x-0 top-0 h-[340px]" />

          {/* Top Bar */}
          <header
            data-tauri-drag-region
            className="relative z-10 flex h-12 shrink-0 items-center justify-between px-6"
          >
            <div className="flex items-center gap-2">
              {history.length > 0 && (
                <button
                  onClick={goBack}
                  className="rounded-full bg-white/[0.07] p-1.5 text-white/70 transition hover:bg-white/[0.14] hover:text-white"
                  title="Atrás"
                >
                  <ChevronLeft className="h-4 w-4" />
                </button>
              )}
            </div>
            {playback.error && (
              <div className="max-w-md truncate rounded-full border border-red-500/25 bg-red-500/15 px-3 py-1 text-[11px] text-red-200 backdrop-blur-md">
                {playback.error}
              </div>
            )}
          </header>

          {/* Scrollable View Body */}
          <div className="relative z-10 flex-1 overflow-y-auto px-7 pb-8">
            {viewError && (
              <div className="mb-5 rounded-xl border border-red-500/25 bg-red-500/10 px-4 py-3 text-xs text-red-200">
                {viewError}
              </div>
            )}

            {viewLoading ? (
              <div className="flex h-64 items-center justify-center text-white/40">
                <Loader2 className="h-6 w-6 animate-spin" />
              </div>
            ) : (
              <div className="animate-fade-in">
                {view.type === "home" && home && (
                  <div className="space-y-9">
                    <div>
                      <h1 className="text-3xl font-bold tracking-tight text-white">
                        Inicio
                      </h1>
                      <p className="mt-1 text-sm text-white/45">
                        Tu música en alta fidelidad desde {connection.serverUrl}
                      </p>
                    </div>

                    {home.recent.length > 0 && (
                      <AlbumSection
                        title="Escuchados recientemente"
                        albums={home.recent}
                        onOpen={(id) => navigate({ type: "album", id })}
                        onPlay={handlePlayAlbum}
                      />
                    )}
                    {home.newest.length > 0 && (
                      <AlbumSection
                        title="Añadidos hace poco"
                        albums={home.newest}
                        onOpen={(id) => navigate({ type: "album", id })}
                        onPlay={handlePlayAlbum}
                      />
                    )}
                    {home.frequent.length > 0 && (
                      <AlbumSection
                        title="Más escuchados"
                        albums={home.frequent}
                        onOpen={(id) => navigate({ type: "album", id })}
                        onPlay={handlePlayAlbum}
                      />
                    )}
                  </div>
                )}

                {view.type === "albums" && (
                  <div className="space-y-6">
                    <h1 className="text-3xl font-bold tracking-tight text-white">
                      Álbumes
                    </h1>
                    <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 2xl:grid-cols-6 gap-5">
                      {albums.map((album) => (
                        <AlbumCard
                          key={album.id}
                          album={album}
                          onOpen={() =>
                            navigate({ type: "album", id: album.id })
                          }
                          onPlay={() => handlePlayAlbum(album.id)}
                        />
                      ))}
                    </div>
                  </div>
                )}

                {view.type === "album" && albumDetail && (
                  <div className="space-y-7">
                    <div className="flex flex-col sm:flex-row items-start sm:items-end gap-7 pt-2">
                      <CoverArt
                        coverId={albumDetail.album.coverArt}
                        alt={albumDetail.album.name}
                        size={600}
                        rounded="rounded-2xl"
                        onAccent={applyAccent}
                        className="h-48 w-48 sm:h-52 sm:w-52 shrink-0 shadow-[0_24px_64px_-12px_rgba(0,0,0,0.75)] ring-1 ring-white/10"
                      />
                      <div className="min-w-0 flex-1 space-y-2">
                        <div className="text-[11px] font-semibold uppercase tracking-widest text-white/45">
                          Álbum
                        </div>
                        <h1 className="text-3xl sm:text-4xl font-bold tracking-tight text-white leading-tight">
                          {albumDetail.album.name}
                        </h1>
                        <div className="flex flex-wrap items-center gap-2 text-sm text-white/60">
                          <button
                            onClick={() =>
                              albumDetail.album.artistId &&
                              navigate({
                                type: "artist",
                                id: albumDetail.album.artistId,
                              })
                            }
                            className="font-semibold text-white hover:underline"
                          >
                            {albumDetail.album.artist}
                          </button>
                          {albumDetail.album.year && (
                            <span>· {albumDetail.album.year}</span>
                          )}
                          <span>
                            · {albumDetail.songs.length} canciones ·{" "}
                            {totalDurationLabel(albumDetail.songs)}
                          </span>
                        </div>
                        <div className="flex items-center gap-3 pt-3">
                          <button
                            onClick={() =>
                              albumDetail.songs.length > 0 &&
                              api.playQueue(albumDetail.songs, 0)
                            }
                            className="flex items-center gap-2 rounded-full bg-white px-6 py-2.5 text-sm font-semibold text-[#0B0B0F] shadow-lg transition hover:scale-[1.03] active:scale-[0.98]"
                          >
                            <Play className="h-4 w-4 fill-current" />
                            Reproducir
                          </button>
                          <button
                            onClick={() => {
                              if (albumDetail.songs.length === 0) return;
                              api.setShuffle(true);
                              const idx = Math.floor(
                                Math.random() * albumDetail.songs.length
                              );
                              api.playQueue(albumDetail.songs, idx);
                            }}
                            className="flex items-center gap-2 rounded-full border border-white/10 bg-white/[0.07] px-5 py-2.5 text-sm font-medium text-white transition hover:bg-white/[0.13]"
                          >
                            <Shuffle className="h-4 w-4" />
                            Aleatorio
                          </button>
                        </div>
                      </div>
                    </div>

                    <div className="space-y-0.5 border-t border-white/[0.06] pt-4">
                      {albumDetail.songs.map((song, idx) => (
                        <SongRow
                          key={song.id}
                          song={song}
                          index={idx}
                          isCurrent={playback.currentSong?.id === song.id}
                          isPlaying={playback.isPlaying}
                          onPlay={() => api.playQueue(albumDetail.songs, idx)}
                          onToggleStar={handleToggleStarSong}
                          onEnqueue={(s) => api.enqueueSong(s)}
                        />
                      ))}
                    </div>
                  </div>
                )}

                {view.type === "artists" && (
                  <div className="space-y-6">
                    <h1 className="text-3xl font-bold tracking-tight text-white">
                      Artistas
                    </h1>
                    <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-6 gap-5">
                      {artists.map((artist) => (
                        <button
                          key={artist.id}
                          onClick={() =>
                            navigate({ type: "artist", id: artist.id })
                          }
                          className="group flex flex-col items-center rounded-2xl p-3 text-center transition hover:bg-white/[0.05]"
                        >
                          <CoverArt
                            coverId={artist.coverArt}
                            alt={artist.name}
                            size={300}
                            rounded="rounded-full"
                            className="aspect-square w-full max-w-[148px] shadow-lg ring-1 ring-white/[0.06] transition-transform duration-300 group-hover:scale-[1.03]"
                          />
                          <div className="mt-3 w-full truncate text-sm font-medium text-white">
                            {artist.name}
                          </div>
                          <div className="text-xs text-white/40">
                            {artist.albumCount}{" "}
                            {artist.albumCount === 1 ? "álbum" : "álbumes"}
                          </div>
                        </button>
                      ))}
                    </div>
                  </div>
                )}

                {view.type === "artist" && artistDetail && (
                  <div className="space-y-8">
                    <div className="flex items-end gap-6 pt-2">
                      <CoverArt
                        coverId={artistDetail.artist.coverArt}
                        alt={artistDetail.artist.name}
                        size={420}
                        rounded="rounded-full"
                        onAccent={applyAccent}
                        className="h-36 w-36 shrink-0 shadow-2xl ring-1 ring-white/10"
                      />
                      <div>
                        <div className="text-[11px] font-semibold uppercase tracking-widest text-white/45">
                          Artista
                        </div>
                        <h1 className="mt-1 text-4xl font-bold tracking-tight text-white">
                          {artistDetail.artist.name}
                        </h1>
                        <p className="mt-1 text-sm text-white/50">
                          {artistDetail.albums.length}{" "}
                          {artistDetail.albums.length === 1
                            ? "álbum"
                            : "álbumes"}
                        </p>
                      </div>
                    </div>

                    <AlbumSection
                      title="Discografía"
                      albums={artistDetail.albums}
                      onOpen={(id) => navigate({ type: "album", id })}
                      onPlay={handlePlayAlbum}
                    />
                  </div>
                )}

                {view.type === "favorites" && starred && (
                  <div className="space-y-8">
                    <div className="flex items-center justify-between">
                      <div>
                        <h1 className="text-3xl font-bold tracking-tight text-white">
                          Favoritos
                        </h1>
                        <p className="mt-1 text-sm text-white/45">
                          {starred.songs.length} canciones marcadas con ❤️
                        </p>
                      </div>
                      {starred.songs.length > 0 && (
                        <button
                          onClick={() => api.playQueue(starred.songs, 0)}
                          className="flex items-center gap-2 rounded-full bg-white px-5 py-2 text-sm font-semibold text-[#0B0B0F] transition hover:scale-[1.03]"
                        >
                          <Play className="h-4 w-4 fill-current" />
                          Reproducir todo
                        </button>
                      )}
                    </div>

                    {starred.songs.length === 0 ? (
                      <div className="rounded-2xl border border-white/[0.06] bg-white/[0.02] p-12 text-center text-sm text-white/40">
                        Aún no tienes canciones favoritas.
                      </div>
                    ) : (
                      <div className="space-y-0.5">
                        {starred.songs.map((song, idx) => (
                          <SongRow
                            key={song.id}
                            song={song}
                            index={idx}
                            showArtist
                            isCurrent={playback.currentSong?.id === song.id}
                            isPlaying={playback.isPlaying}
                            onPlay={() => api.playQueue(starred.songs, idx)}
                            onToggleStar={handleToggleStarSong}
                            onEnqueue={(s) => api.enqueueSong(s)}
                          />
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {view.type === "playlists" && (
                  <div className="space-y-6">
                    <h1 className="text-3xl font-bold tracking-tight text-white">
                      Playlists
                    </h1>
                    {playlists.length === 0 ? (
                      <div className="rounded-2xl border border-white/[0.06] bg-white/[0.02] p-12 text-center text-sm text-white/40">
                        No hay playlists creadas en Navidrome.
                      </div>
                    ) : (
                      <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 gap-5">
                        {playlists.map((pl) => (
                          <button
                            key={pl.id}
                            onClick={() =>
                              navigate({ type: "playlist", id: pl.id })
                            }
                            className="group text-left rounded-2xl p-2.5 transition hover:bg-white/[0.05]"
                          >
                            <CoverArt
                              coverId={pl.coverArt}
                              alt={pl.name}
                              size={360}
                              rounded="rounded-xl"
                              className="aspect-square w-full shadow-lg"
                            />
                            <div className="mt-2.5 truncate text-sm font-medium text-white">
                              {pl.name}
                            </div>
                            <div className="text-xs text-white/40">
                              {pl.songCount} canciones
                            </div>
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {view.type === "playlist" && playlistDetail && (
                  <div className="space-y-7">
                    <div className="flex items-end gap-6 pt-2">
                      <CoverArt
                        coverId={playlistDetail.playlist.coverArt}
                        alt={playlistDetail.playlist.name}
                        size={480}
                        rounded="rounded-2xl"
                        onAccent={applyAccent}
                        className="h-44 w-44 shrink-0 shadow-2xl ring-1 ring-white/10"
                      />
                      <div className="space-y-2">
                        <div className="text-[11px] font-semibold uppercase tracking-widest text-white/45">
                          Playlist
                        </div>
                        <h1 className="text-3xl sm:text-4xl font-bold tracking-tight text-white">
                          {playlistDetail.playlist.name}
                        </h1>
                        {playlistDetail.playlist.comment && (
                          <p className="text-sm text-white/50">
                            {playlistDetail.playlist.comment}
                          </p>
                        )}
                        <p className="text-xs text-white/40">
                          {playlistDetail.songs.length} canciones ·{" "}
                          {totalDurationLabel(playlistDetail.songs)}
                        </p>
                        <div className="pt-2">
                          <button
                            onClick={() =>
                              playlistDetail.songs.length > 0 &&
                              api.playQueue(playlistDetail.songs, 0)
                            }
                            className="flex items-center gap-2 rounded-full bg-white px-6 py-2.5 text-sm font-semibold text-[#0B0B0F] transition hover:scale-[1.03]"
                          >
                            <Play className="h-4 w-4 fill-current" />
                            Reproducir
                          </button>
                        </div>
                      </div>
                    </div>

                    <div className="space-y-0.5 border-t border-white/[0.06] pt-4">
                      {playlistDetail.songs.map((song, idx) => (
                        <SongRow
                          key={`${song.id}-${idx}`}
                          song={song}
                          index={idx}
                          showArtist
                          isCurrent={playback.currentSong?.id === song.id}
                          isPlaying={playback.isPlaying}
                          onPlay={() =>
                            api.playQueue(playlistDetail.songs, idx)
                          }
                          onToggleStar={handleToggleStarSong}
                          onEnqueue={(s) => api.enqueueSong(s)}
                        />
                      ))}
                    </div>
                  </div>
                )}
                {view.type === "request" && (
                  <RequestView
                    musicReqUrl={config?.musicReqUrl || "http://192.168.10.26:5056"}
                    onJobCompleted={refreshLibraryAfterDownload}
                  />
                )}
              </div>
            )}
          </div>
        </main>

        {/* Full-screen Lyrics Overlay */}
        {showLyrics && (
          <LyricsOverlay
            song={playback.currentSong}
            positionSecs={playback.positionSecs}
            onSeek={(s) => api.seekTo(s)}
            onClose={() => setShowLyrics(false)}
            onAccent={applyAccent}
          />
        )}

        {/* Queue Drawer */}
        {showQueue && (
          <QueueDrawer
            playback={playback}
            onPlayIndex={(idx) => api.playQueueIndex(idx)}
            onRemove={(idx) => api.removeFromQueue(idx)}
            onMove={(from, to) => api.moveQueueItem(from, to)}
            onClear={() => api.clearQueue()}
            onClose={() => setShowQueue(false)}
          />
        )}
      </div>

      {/* Bottom Playback Bar */}
      <PlayerBar
        playback={playback}
        showLyrics={showLyrics}
        showQueue={showQueue}
        onTogglePause={() => api.togglePause()}
        onNext={() => api.nextTrack()}
        onPrev={() => api.prevTrack()}
        onSeek={(s) => api.seekTo(s)}
        onVolume={(v) => api.setVolume(v)}
        onToggleShuffle={() => api.setShuffle(!playback.shuffle)}
        onCycleRepeat={(mode: RepeatMode) => api.setRepeat(mode)}
        onToggleStar={handleToggleStarSong}
        onToggleLyrics={() => setShowLyrics((p) => !p)}
        onToggleQueue={() => setShowQueue((p) => !p)}
        onAccent={applyAccent}
        onOpenAlbum={(id) => navigate({ type: "album", id })}
        onOpenArtist={(id) => navigate({ type: "artist", id })}
      />

      {/* Cmd+K Search Modal */}
      {showSearch && (
        <CommandSearch
          onClose={() => setShowSearch(false)}
          onPlaySong={(songs, idx) => api.playQueue(songs, idx)}
          onOpenAlbum={(id) => navigate({ type: "album", id })}
          onOpenArtist={(id) => navigate({ type: "artist", id })}
        />
      )}

      {/* Settings Modal */}
      {showSettings && config && (
        <SettingsModal
          config={config}
          onConfigUpdated={(cfg) => setConfig(cfg)}
          onLogout={handleLogout}
          onClose={() => setShowSettings(false)}
        />
      )}
    </div>
  );
}

function AlbumSection({
  title,
  albums,
  onOpen,
  onPlay,
}: {
  title: string;
  albums: Album[];
  onOpen: (id: string) => void;
  onPlay: (id: string) => void;
}) {
  return (
    <section className="space-y-4">
      <h2 className="text-lg font-semibold tracking-tight text-white/95">
        {title}
      </h2>
      <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 2xl:grid-cols-6 gap-5">
        {albums.map((album) => (
          <AlbumCard
            key={album.id}
            album={album}
            onOpen={() => onOpen(album.id)}
            onPlay={() => onPlay(album.id)}
          />
        ))}
      </div>
    </section>
  );
}

function AlbumCard({
  album,
  onOpen,
  onPlay,
}: {
  album: Album;
  onOpen: () => void;
  onPlay: () => void;
}) {
  return (
    <div
      onClick={onOpen}
      className="group cursor-pointer rounded-2xl p-2 transition-colors hover:bg-white/[0.05]"
    >
      <div className="relative aspect-square w-full overflow-hidden rounded-xl shadow-[0_10px_28px_-10px_rgba(0,0,0,0.7)]">
        <CoverArt
          coverId={album.coverArt}
          alt={album.name}
          size={260}
          rounded="rounded-xl"
          className="h-full w-full transition-transform duration-300 group-hover:scale-[1.03]"
        />
        <button
          onClick={(e) => {
            e.stopPropagation();
            onPlay();
          }}
          title={`Reproducir ${album.name}`}
          className="absolute bottom-2.5 right-2.5 flex h-10 w-10 translate-y-1.5 items-center justify-center rounded-full bg-white text-[#0B0B0F] opacity-0 shadow-xl transition-all duration-200 hover:scale-105 group-hover:translate-y-0 group-hover:opacity-100"
        >
          <Play className="h-4 w-4 fill-current ml-0.5" />
        </button>
      </div>
      <div className="mt-2.5 px-0.5">
        <div className="truncate text-[13.5px] font-medium text-white/95">
          {album.name}
        </div>
        <div className="truncate text-xs text-white/45">
          {album.artist}
          {album.year ? ` · ${album.year}` : ""}
        </div>
      </div>
    </div>
  );
}
