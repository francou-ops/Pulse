import { useRef, useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  ChevronLeft,
  ChevronRight,
  Copy,
  Disc3,
  Download,
  HardDrive,
  Heart,
  Home,
  Info,
  ListEnd,
  ListMusic,
  ListPlus,
  Loader2,
  Mic,
  Mic2,
  MoreHorizontal,
  PanelLeftClose,
  PanelLeftOpen,
  Play,
  RefreshCw,
  Search,
  MonitorSpeaker,
  Settings,
  Shuffle,
  Trash2,
} from "lucide-react";
import { api, clearMemoryCoverCache } from "./api";
import { AlbumGrid } from "./components/AlbumGrid";
import { CommandSearch } from "./components/CommandSearch";
import { ConnectModal, currentPosition, type ConnectDevice } from "./components/ConnectModal";
import { ContextMenu, type ContextMenuItem } from "./components/ContextMenu";
import { CoverArt } from "./components/CoverArt";
import { DeleteServerModal } from "./components/DeleteServerModal";
import { DownloadQualitySheet } from "./components/DownloadQualitySheet";
import { DownloadsView } from "./components/DownloadsView";
import { LyricsOverlay } from "./components/LyricsOverlay";
import { MobileNowPlaying } from "./components/MobileNowPlaying";
import { Onboarding } from "./components/Onboarding";
import { PlayerBar } from "./components/PlayerBar";
import { QueueDrawer } from "./components/QueueDrawer";
import { RequestActivity, RequestStack } from "./components/RequestActivity";
import { useMusicRequests } from "./hooks/useMusicRequests";
import { RequestView } from "./components/RequestView";
import { SettingsModal } from "./components/SettingsModal";
import { SongInfoModal } from "./components/SongInfoModal";
import { SongRow } from "./components/SongRow";
import type { Update } from "@tauri-apps/plugin-updater";
import { checkForUpdateSafe } from "./updater";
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
  StreamingQuality,
} from "./types";
import { formatBytes, formatDuration, formatEta, formatTransferRate, totalDurationLabel } from "./utils";

function savedConnectName() {
  const name = localStorage.getItem("pulse_connect_name")?.trim();
  return name && !["Este equipo", "Este teléfono", "Android", "Pulse Desktop"].includes(name) ? name : null;
}

type ViewState =
  | { type: "home" }
  | { type: "albums" }
  | { type: "album"; id: string }
  | { type: "artists" }
  | { type: "artist"; id: string }
  | { type: "favorites" }
  | { type: "playlists" }
  | { type: "playlist"; id: string }
  | { type: "request"; query?: string }
  | { type: "downloads" };

function playbackStorageKey(status: ConnectionStatus) {
  return "pulse.playback." + JSON.stringify([status.serverUrl, status.username]);
}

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
  const [forwardHistory, setForwardHistory] = useState<ViewState[]>([]);

  const [playback, setPlayback] = useState<PlaybackState>(INITIAL_PLAYBACK);
  const [showLyrics, setShowLyrics] = useState(false);
  const [showQueue, setShowQueue] = useState(false);
  const [showRequests, setShowRequests] = useState(false);
  const [searchPreset, setSearchPreset] = useState("");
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

  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
    kind: "song" | "album";
    song?: Song;
    album?: Album;
  } | null>(null);
  const [infoSong, setInfoSong] = useState<Song | null>(null);
  const [deleteAlbum, setDeleteAlbum] = useState<Album | null>(null);
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [showMobileNowPlaying, setShowMobileNowPlaying] = useState(false);
  const [downloadSelection, setDownloadSelection] = useState<{title: string; songs: Song[]} | null>(null);
  const [showConnect, setShowConnect] = useState(false);
  const [favoriteGenre, setFavoriteGenre] = useState<string>("Todos");
  const [connectDeviceId] = useState<string>(() => {
    try {
      const existing = localStorage.getItem("pulse_connect_device_id");
      if (existing) return existing.startsWith("p2-") ? existing : `p2-${existing}`;
      const generated = `p2-pulse-${Math.random().toString(36).slice(2, 10)}`;
      localStorage.setItem("pulse_connect_device_id", generated);
      return generated;
    } catch {
      return `p2-pulse-${Math.random().toString(36).slice(2, 10)}`;
    }
  });
  const [toast, setToast] = useState<string | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => {
      setToast((prev) => (prev === msg ? null : prev));
    }, 2200);
  }, []);

  const copyText = useCallback(
    async (text: string, label: string) => {
      try {
        await navigator.clipboard.writeText(text);
        showToast(label);
      } catch {
        showToast("No se pudo copiar");
      }
    },
    [showToast]
  );

  const openSongMenu = useCallback((song: Song, x: number, y: number) => {
    setContextMenu({ x, y, kind: "song", song });
  }, []);

  const openAlbumMenu = useCallback((album: Album, x: number, y: number) => {
    setContextMenu({ x, y, kind: "album", album });
  }, []);

  const applyAccent = useCallback((rgb: string) => {
    document.documentElement.style.setProperty("--accent-rgb", rgb);
  }, []);

  const resumeKey = useRef<string | null>(null);

  // Keep playback history local to the device and scoped to the Navidrome account.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    let pending: PlaybackState | undefined;
    let lastSaved = "";
    function save() {
      const key = resumeKey.current;
      if (!key || !pending || pending.isLoading || pending.error) return;
      const { currentSong, queue, queueIndex, positionSecs } = pending;
      try {
        if (!currentSong) {
          localStorage.removeItem(key);
          lastSaved = "";
          return;
        }
        const position = Math.floor(positionSecs * 10) / 10;
        const value = JSON.stringify({ queue, queueIndex, position });
        if (value !== lastSaved) {
          localStorage.setItem(key, value);
          lastSaved = value;
        }
      } catch {
        // The player still works if device storage is unavailable.
      }
    }
    const timer = window.setInterval(save, 1000);
    window.addEventListener("pagehide", save);
    document.addEventListener("visibilitychange", save);
    (async () => {
      try {
        const [cfg, status] = await Promise.all([api.getConfig(), api.restoreSession()]);
        if (disposed) return;
        setConfig(cfg);
        setConnection(status);
        if (status.connected && status.error) setView({ type: "downloads" });
        if (status.connected) resumeKey.current = playbackStorageKey(status);
        unlisten = await listen<PlaybackState>("pulse://playback", ({ payload }) => {
          const previous = pending;
          pending = payload;
          setPlayback(payload);
          if (!previous || previous.currentSong?.id !== payload.currentSong?.id ||
              previous.isPlaying !== payload.isPlaying || previous.isLoading !== payload.isLoading ||
              Math.abs(previous.positionSecs - payload.positionSecs) > 1) save();
        });
        if (disposed) { unlisten(); return; }
        const playback = await api.getPlaybackState();
        if (disposed) return;
        if (!pending) setPlayback(playback);
        const key = resumeKey.current;
        if (key && !playback.currentSong && !pending?.currentSong) {
          try {
            const raw = localStorage.getItem(key);
            if (raw) {
              const { queue, queueIndex, position } = JSON.parse(raw);
              if (Array.isArray(queue) && Number.isInteger(queueIndex) &&
                  queue[queueIndex]?.id && Number.isFinite(position) && position >= 0) {
                await api.playQueue(queue, queueIndex, position, false, true);
              }
            }
          } catch {
            // An unreadable snapshot should never block startup.
          }
        }
      } catch (error) {
        if (!disposed) setConnection({
          connected: false,
          serverUrl: null,
          username: null,
          serverVersion: null,
          error: String(error),
        });
      } finally {
        if (!disposed) setBooting(false);
      }
    })();
    return () => {
      disposed = true;
      save();
      window.clearInterval(timer);
      window.removeEventListener("pagehide", save);
      document.removeEventListener("visibilitychange", save);
      unlisten?.();
    };
  }, []);

  // Silent background update check 5s after startup
  useEffect(() => {
    const timer = setTimeout(() => {
      checkForUpdateSafe().then((upd) => {
        if (upd) setAvailableUpdate(upd);
      });
    }, 5000);
    return () => clearTimeout(timer);
  }, []);

  const latest = useRef(playback);
  latest.current = playback;
  const [albumGenre, setAlbumGenre] = useState("");
  const [selectedAlbums, setSelectedAlbums] = useState<Set<string> | null>(null);
  const [albumBatchBusy, setAlbumBatchBusy] = useState(false);
  const [batchProgress, setBatchProgress] = useState<string | null>(null);
  const visibleAlbums = useMemo(() => albums.filter(album =>
    !albumGenre || album.genre?.trim() === albumGenre), [albums, albumGenre]);
  const visibleSelectedCount = selectedAlbums ? visibleAlbums.filter(album => selectedAlbums.has(album.id)).length : 0;
  useEffect(() => { if (view.type !== "albums") setSelectedAlbums(null); }, [view.type]);
  const [creating, setCreating] = useState(false);
  const [saved, setSaved] = useState(new Map<string,string | null>());
  const albumCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const id of saved.values()) if (id) counts.set(id, (counts.get(id) ?? 0) + 1);
    return counts;
  }, [saved]);
  const [progress, setProgress] = useState("");
  const sessionId = useRef(0);
  const tail = useRef(Promise.resolve());
  const count = useRef(0);
  const activeDownload = useRef<{song: Song; startedAt: number} | null>(null);
  useEffect(() => {
    if (!connection?.connected) return;
    let active = true;
    const refreshDownloads = () => {
      api.listDownloads().then(items => {
        if (active) setSaved(new Map(items.map(t => [t.song.id, t.song.albumId])));
      }).catch(() => {});
    };
    refreshDownloads();
    window.addEventListener("downloads-changed", refreshDownloads);
    const stop = listen<[string, number, number | null]>("download-progress", ({payload: [id, bytes, total]}) => {
      const task = activeDownload.current;
      if (!active || !task || task.song.id !== id) return;
      const speed = bytes / Math.max(.1, (performance.now() - task.startedAt) / 1000);
      const remaining = total && speed > 0 ? Math.ceil(Math.max(0, total - bytes) / speed) : null;
      const amount = total ? `${Math.min(100, Math.floor(100 * bytes / total))}%` : formatBytes(bytes);
      setProgress([`${count.current} pendientes`, task.song.title, amount, formatTransferRate(speed),
        remaining === null ? "Tiempo sin estimar" : remaining ? `~${formatDuration(remaining)} para esta pista` : "Guardando…"
      ].join(" · "));
    });
    return () => {
      active = false;
      window.removeEventListener("downloads-changed", refreshDownloads);
      void stop.then(f => f());
    };
  }, [connection?.connected, connection?.serverUrl, connection?.username]);
  function download(song: Song, quality: Parameters<typeof api.downloadSong>[1]) {
    const session = sessionId.current;
    count.current++;
    const job = tail.current.then(async () => {
      if (session !== sessionId.current) throw Error("Sesión finalizada");
      activeDownload.current = {song, startedAt: performance.now()};
      setProgress(`${count.current} pendientes · ${song.title} · Conectando…`);
      await api.downloadSong(song,quality);
      if (session !== sessionId.current) return;
      setSaved(old => new Map(old).set(song.id,song.albumId));
    }).finally(() => {
      activeDownload.current = null;
      if (--count.current === 0) {
        setProgress("");
        window.dispatchEvent(new Event("downloads-changed"));
      }
    });
    tail.current = job.catch(() => {});
    return job;
  }

  async function downloadAlbum(songs: Song[], quality = config?.downloadQuality) {
    const jobs = await Promise.allSettled(songs.map(song => download(song, quality)));
    const ok = jobs.filter(j => j.status === "fulfilled").length;
    showToast(`Descargadas ${ok}/${songs.length} canciones`);
  }

  const androidDevice = /android/i.test(navigator.userAgent);
  const [deviceName, setDeviceName] = useState(() => savedConnectName() || (/android/i.test(navigator.userAgent) ? "Este teléfono" : "Este equipo"));
  const [remoteOutput, setRemoteOutput] = useState<ConnectDevice | null>(null);
  const [receiver, setReceiver] = useState<{id: string; name: string} | null>(null);
  useEffect(() => {
    const rename = () => setDeviceName(savedConnectName() || deviceName);
    window.addEventListener("pulse-device-renamed", rename);
    return () => window.removeEventListener("pulse-device-renamed", rename);
  }, [deviceName]);

  const outputId = remoteOutput?.deviceId;
  const latestOutput = useRef(remoteOutput);
  latestOutput.current = remoteOutput;
  useEffect(() => {
    if (androidDevice) void invoke("set_android_connect_output", {output: latestOutput.current}).catch(() => {});
  }, [androidDevice, outputId]);
  const [resumePeer, setResumePeer] = useState<ConnectDevice | null>(null);
  useEffect(() => {
    setResumePeer(null);
    if (!connection?.connected || !config?.musicReqUrl?.trim()) return;
    let active = true;
    let pending = false;
    let misses = 0;
    async function refreshPeers() {
      if (pending) return;
      pending = true;
      try {
        const peers = await api.connectGetDevices() as unknown as ConnectDevice[];
        if (!active) return;
        const other = peers.filter(d => d.deviceId !== connectDeviceId && d.deviceId !== connectDeviceId.replace(/^p2-/, "") && d.songId && d.updatedAt);
        setResumePeer(other.sort((a,b) => Number(Boolean(b.isPlaying)) - Number(Boolean(a.isPlaying)) || (b.updatedAt ?? 0) - (a.updatedAt ?? 0))[0] ?? null);
        if (!outputId) return;
        const peer = peers.find(d => d.deviceId === outputId);
        if (peer) {
          misses = 0;
          setRemoteOutput(current => current?.deviceId === peer.deviceId &&
            (peer.updatedAt ?? 0) >= (current.updatedAt ?? 0) ? peer : current);
        }
        else if (++misses >= 3) setRemoteOutput(null);
      } catch {
        // Keep the last confirmed destination during temporary network errors.
      } finally { pending = false; }
    }
    void refreshPeers();
    const timer = window.setInterval(refreshPeers, outputId ? 1000 : 3500);
    return () => { active = false; window.clearInterval(timer); };
  }, [outputId, connectDeviceId, connection?.connected, config?.musicReqUrl]);

  async function startAt(songId: string, position: number, paused: boolean) {
    const song = await api.getSong(songId);
    await api.playQueue([song], 0, position, false, paused);
    for (let attempt = 0; attempt < 100; attempt++) {
      await new Promise(resolve => setTimeout(resolve, 200));
      const state = await api.getPlaybackState();
      if (state.currentSong?.id !== songId) continue;
      if (state.error) throw new Error(state.error);
      if (!state.isLoading && state.isPlaying !== paused) return;
    }
    throw new Error("Pulse no pudo cargar la canción en el dispositivo de destino.");
  }

  async function bringHere(incoming: ConnectDevice) {
    if (!incoming.songId) return;
    transferSequence.current++;
    await startAt(incoming.songId, currentPosition(incoming), !incoming.isPlaying);
    if (incoming.isPlaying) await api.connectSendCommand({targetDeviceId: incoming.deviceId, action: "pause"});
    setRemoteOutput(null);
  }

  async function selectOutput(device: ConnectDevice) {
    if (receiver) {
      if (device.deviceId !== connectDeviceId) throw new Error("Vuelve a este dispositivo antes de cambiar a otro equipo Pulse.");
      await invoke("control_lan", {id: receiver.id, action: "Stop"});
      setReceiver(null);
      await api.setPlaying(true);
      return;
    }
    const local = latest.current;
    const source = remoteOutput ?? {
      deviceId: connectDeviceId, deviceName, platform: localOutput.platform,
      songId: local.currentSong?.id, positionSec: local.positionSecs,
      durationSec: local.durationSecs, isPlaying: local.isPlaying
    };
    if (device.deviceId === connectDeviceId || (!source.songId && device.songId)) {
      const incoming = device.deviceId === connectDeviceId ? remoteOutput : device;
      if (incoming) await bringHere(incoming);
      return;
    }
    if (!source.songId) return;
    const queueIds = source.deviceId === connectDeviceId
      ? local.queue.slice(local.queueIndex + 1, local.queueIndex + 13).map(song => song.id)
      : [];
    const confirmed = await transferTrack(device, source.songId, currentPosition(source), Boolean(source.isPlaying), queueIds);
    if (!confirmed) return;
    setRemoteOutput(confirmed);
    if (source.isPlaying && source.deviceId === connectDeviceId) {
      if (latest.current.currentSong?.id === source.songId) await api.setPlaying(false);
    } else if (source.isPlaying) {
      await api.connectSendCommand({targetDeviceId: source.deviceId, action: "pause"});
    }
  }

  const transferSequence = useRef(0);
  const transferRequests = useRef<Promise<void>>(Promise.resolve());
  useEffect(() => () => { transferSequence.current++; }, [outputId]);

  async function transferTrack(device: ConnectDevice, songId: string, position: number, playing: boolean, queueIds: string[]) {
    if (!device.deviceId.startsWith("p2-")) {
      throw new Error(`${device.deviceName} necesita Pulse 0.3.27 o posterior.`);
    }
    const sequence = ++transferSequence.current;
    const transfer = { targetDeviceId: device.deviceId, songId, value: position };
    const send = transferRequests.current.then(async () => {
      if (sequence !== transferSequence.current) return;
      try {
        await api.connectSendCommand({...transfer, action: playing ? "transfer" : "transfer_paused", ...(queueIds.length ? {queueIds} : {})});
      } catch (error) {
        if (!String(error).includes("HTTP 400")) throw error;
        await api.connectSendCommand({...transfer, action: playing ? "play" : "pause"});
      }
    });
    transferRequests.current = send.catch(() => {});
    await send;
    for (let attempt = 0; attempt < 24; attempt++) {
      await new Promise(resolve => setTimeout(resolve, 750));
      if (sequence !== transferSequence.current) return;
      const peers = await api.connectGetDevices() as unknown as ConnectDevice[];
      if (sequence !== transferSequence.current) return;
      const confirmed = peers.find(peer => peer.deviceId === device.deviceId && peer.songId === songId &&
        (peer.updatedAt ?? 0) > (device.updatedAt ?? 0) && Boolean(peer.isPlaying) === playing &&
        Math.abs((peer.positionSec ?? 0) - position) < (playing ? 12 : 2));
      if (confirmed) return confirmed;
    }
    throw new Error(`${device.deviceName} no confirmó el cambio de canción.`);
  }

  async function playSelection(songs: Song[], index: number, position = 0, original = false) {
    if (!remoteOutput) return api.playQueue(songs, index, position || undefined, original);
    const song = songs[index];
    if (!song) return;
    try {
      const confirmed = await transferTrack(remoteOutput, song.id, position, true,
        songs.slice(index + 1, index + 13).map(entry => entry.id));
      if (confirmed) setRemoteOutput(confirmed);
    } catch (error) {
      showToast(String(error));
    }
  }

  const localOutput: ConnectDevice = {
    deviceId: connectDeviceId, deviceName, platform: androidDevice ? "android" : "desktop",
    songId: playback.currentSong?.id, title: playback.currentSong?.title, isPlaying: playback.isPlaying,
  };

  useEffect(() => {
    let active = true;
    void invoke<string | null>("connect_device_name").then(name => {
      if (active && name && !savedConnectName()) setDeviceName(name);
    }).catch(() => {});
    return () => { active = false; };
  }, []);

  useEffect(() => {
    void invoke("register_connect", {deviceId: connectDeviceId, deviceName}).catch(error => showToast(String(error)));
  }, [connectDeviceId, deviceName]);

  const [remoteSeek, setRemoteSeek] = useState<{
    deviceId: string; songId: string | undefined; position: number; sentAt: number; updatedAt: number;
  } | null>(null);
  const [remoteTime, setRemoteTime] = useState(Date.now);
  useEffect(() => {
    if (!outputId) return;
    const timer = window.setInterval(() => setRemoteTime(Date.now()), 250);
    return () => window.clearInterval(timer);
  }, [outputId]);

  const remoteSong: Song | null = remoteOutput?.songId ? {
    id: remoteOutput.songId, title: remoteOutput.title || "Canción en reproducción",
    artist: remoteOutput.artist || "", album: remoteOutput.album || "",
    coverArt: remoteOutput.coverArt || null, duration: remoteOutput.durationSec ?? 0,
    artistId: null, albumId: null, track: null, discNumber: null, year: null,
    suffix: null, bitRate: null, samplingRate: null, bitDepth: null, starred: false,
  } : null;
  const remotePosition = remoteOutput ? currentPosition(remoteOutput, remoteTime) : 0;
  const seekPosition = remoteSeek && remoteOutput?.isPlaying
    ? remoteSeek.position + Math.max(0, remoteTime - remoteSeek.sentAt) / 1000
    : remoteSeek?.position ?? 0;
  const showPendingSeek = remoteSeek && remoteOutput &&
    remoteSeek.deviceId === remoteOutput.deviceId && remoteSeek.songId === remoteOutput.songId &&
    remoteTime - remoteSeek.sentAt < 4000 &&
    !((remoteOutput.updatedAt ?? 0) > remoteSeek.updatedAt && Math.abs(remotePosition - seekPosition) < 1.5);

  const playerState: PlaybackState = remoteOutput ? {
    ...INITIAL_PLAYBACK, currentSong: remoteSong, queue: remoteSong ? [remoteSong] : [],
    durationSecs: remoteOutput.durationSec ?? 0, positionSecs: showPendingSeek ? Math.min(remoteOutput.durationSec || Infinity, seekPosition) : remotePosition,
    volume: remoteOutput.volume ?? playback.volume, isPlaying: Boolean(remoteOutput.isPlaying),
    qualityLabel: remoteOutput.deviceName,
  } : playback;

  function sendPlaybackControl(action: string, local: () => Promise<unknown>, value?: number) {
    const pendingSeek = remoteOutput && action === "seek" && value !== undefined ? {
      deviceId: remoteOutput.deviceId, songId: remoteOutput.songId, position: value,
      sentAt: Date.now(), updatedAt: remoteOutput.updatedAt ?? 0,
    } : null;
    if (pendingSeek) setRemoteSeek(pendingSeek);
    const task = remoteOutput
      ? api.connectSendCommand({targetDeviceId: remoteOutput.deviceId, action, ...(value === undefined ? {} : {value})})
      : local();
    void task.catch(error => {
      if (pendingSeek) setRemoteSeek(current => current === pendingSeek ? null : current);
      showToast(String(error));
    });
  }

  const toggleActivePlayback = () => sendPlaybackControl(remoteOutput?.isPlaying ? "pause" : "play", api.togglePause);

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
        toggleActivePlayback();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [connection?.connected, showSearch, showSettings, remoteOutput]);

  const navigate = useCallback(
    (next: ViewState) => {
      setHistory((prev) => [...prev.slice(-24), view]);
      setForwardHistory([]);
      setView(next);
      setShowLyrics(false);
    },
    [view]
  );

  async function openSongContext(song: Song, kind: "album" | "artist") {
    const linkedId = (track: Song) => kind === "album" ? track.albumId : track.artistId;
    try {
      let id = linkedId(song);
      if (!id) {
        // Pulse Connect can report the track before it has full library metadata.
        const full = await api.getSong(song.id).catch(() => song);
        id = linkedId(full);
        if (!id) {
          const name = kind === "album" ? full.album : full.artist;
          const normalized = (value: string) => value.trim().toLocaleLowerCase();
          if (name.trim()) {
            const matches = await api.searchLibrary(name);
            const exact = kind === "album"
              ? matches.albums.filter(album => normalized(album.name) === normalized(name) &&
                  (!full.artist || normalized(album.artist) === normalized(full.artist)))
              : matches.artists.filter(artist => normalized(artist.name) === normalized(name));
            if (exact.length === 1) id = exact[0].id;
          }
        }
      }
      if (!id) {
        showToast(kind === "album" ? "No encontré el álbum en tu biblioteca." : "No encontré el artista en tu biblioteca.");
        return;
      }
      navigate(kind === "album" ? { type: "album", id } : { type: "artist", id });
      setShowMobileNowPlaying(false);
    } catch (error) {
      showToast(String(error));
    }
  }

  const goBack = useCallback(() => {
    setHistory((prev) => {
      if (prev.length === 0) return prev;
      const last = prev[prev.length - 1];
      setForwardHistory((f) => [view, ...f.slice(0, 24)]);
      setView(last);
      setShowLyrics(false);
      return prev.slice(0, -1);
    });
  }, [view]);

  useEffect(() => {
    const onBack = () => {
      if (downloadSelection) setDownloadSelection(null);
      else if (showRequests) setShowRequests(false);
      else if (showConnect) setShowConnect(false);
      else if (deleteAlbum) setDeleteAlbum(null);
      else if (infoSong) setInfoSong(null);
      else if (contextMenu) setContextMenu(null);
      else if (showSettings) setShowSettings(false);
      else if (showSearch) setShowSearch(false);
      else if (showQueue) setShowQueue(false);
      else if (showLyrics) setShowLyrics(false);
      else if (showMobileNowPlaying) setShowMobileNowPlaying(false);
      else if (history.length) goBack();
      else if (view.type !== "home") setView({ type: "home" });
    };
    window.addEventListener("pulse-android-back", onBack);
    return () => window.removeEventListener("pulse-android-back", onBack);
  }, [showRequests, downloadSelection, showConnect, deleteAlbum, infoSong, contextMenu, showSettings, showSearch,
    showQueue, showLyrics, showMobileNowPlaying, history.length, goBack, view.type]);

  const goForward = useCallback(() => {
    setForwardHistory((prev) => {
      if (prev.length === 0) return prev;
      const next = prev[0];
      setHistory((h) => [...h.slice(-24), view]);
      setView(next);
      setShowLyrics(false);
      return prev.slice(1);
    });
  }, [view]);

  // Mouse side buttons (Back = button 3, Forward = button 4) & Cmd+[/] / Alt+Arrows
  useEffect(() => {
    if (!connection?.connected) return;
    const onMouseDown = (e: MouseEvent) => {
      if (e.button === 3 || e.button === 4) {
        e.preventDefault();
      }
    };
    const onMouseUp = (e: MouseEvent) => {
      if (e.button === 3) {
        e.preventDefault();
        goBack();
      } else if (e.button === 4) {
        e.preventDefault();
        goForward();
      }
    };
    const onNavKey = (e: KeyboardEvent) => {
      if (
        (e.metaKey && e.key === "[") ||
        (e.altKey && e.key === "ArrowLeft")
      ) {
        e.preventDefault();
        goBack();
      } else if (
        (e.metaKey && e.key === "]") ||
        (e.altKey && e.key === "ArrowRight")
      ) {
        e.preventDefault();
        goForward();
      }
    };
    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("mouseup", onMouseUp);
    window.addEventListener("keydown", onNavKey);
    return () => {
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("mouseup", onMouseUp);
      window.removeEventListener("keydown", onNavKey);
    };
  }, [connection?.connected, goBack, goForward]);

  const allAlbums = useCallback(async () => {
    const items = new Map<string,Album>();
    for (;;) {
      const page = await api.getAlbums("alphabeticalByName",500,items.size);
      const before = items.size;
      page.forEach(a => items.set(a.id,a));
      if (page.length < 500 || before === items.size) return [...items.values()];
    }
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
          setAlbumGenre("");
          setAlbums(await allAlbums());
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
        allAlbums(),
      ]);
      setHome(h);
      setAlbums(a);
    } catch {
      // Ignore transient network errors
    }
  }, []);

  const requestScope = JSON.stringify([connection?.serverUrl, connection?.username, config?.musicReqUrl]);
  const canRequest = Boolean(connection?.connected && config?.musicReqUrl?.trim());
  const requestActivity = useMusicRequests(requestScope, canRequest, refreshLibraryAfterDownload);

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
        await playSelection(detail.songs, 0);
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

  async function handleToggleStarAlbum(album: Album, nextStar = !album.starred, notify = true) {
    try {
      await api.toggleStar(album.id, "album", nextStar);
      setAlbums((prev) =>
        prev.map((a) => (a.id === album.id ? { ...a, starred: nextStar } : a))
      );
      setAlbumDetail(detail => detail?.album.id === album.id
        ? {...detail, album: {...detail.album, starred: nextStar}} : detail);
      setArtistDetail(detail => detail && {...detail, albums: detail.albums.map(a =>
        a.id === album.id ? {...a, starred: nextStar} : a)});
      const update = (items: Album[]) => items.map(a => a.id === album.id ? {...a, starred: nextStar} : a);
      setHome(data => data && {recent: update(data.recent), newest: update(data.newest), frequent: update(data.frequent)});
      if (notify) showToast(nextStar ? "Álbum añadido a favoritos" : "Álbum quitado de favoritos");
    } catch (error) {
      if (!notify) throw error;
      showToast("Error actualizando favoritos");
    }
  }

  async function applyAlbumBatch(action: "next" | "favorite" | "download") {
    if (!selectedAlbums?.size || albumBatchBusy) return;
    if (action === "next" && remoteOutput) {
      showToast("La cola se edita en el dispositivo de salida.");
      return;
    }
    const selection = albums.filter(album => selectedAlbums.has(album.id));
    const session = sessionId.current;
    setAlbumBatchBusy(true);
    let failures = 0;
    let completed = 0;
    const queue: Song[] = [];
    const seen = new Set<string>();
    const batchStartedAt = performance.now();
    let estimatedTracks = selection.reduce((total, album) => total + Math.max(0, album.songCount), 0);
    let unknownAlbums = selection.filter(album => album.songCount <= 0).length;
    let remainingTracks = estimatedTracks;
    let completedAlbums = 0;
    let successfulTracks = 0;
    function updateBatchProgress() {
      if (action !== "download" || session !== sessionId.current) return;
      const elapsed = (performance.now() - batchStartedAt) / 1000;
      const eta = successfulTracks >= 2 && !unknownAlbums && remainingTracks > 0
        ? formatEta(elapsed / successfulTracks * remainingTracks) : null;
      const countLabel = unknownAlbums ? `${successfulTracks} descargadas` : `${successfulTracks}/${estimatedTracks} descargadas`;
      setBatchProgress(`Lote · ${completedAlbums}/${selection.length} álbumes procesados · ${countLabel}` +
        (eta ? ` · ${eta} para el lote` : remainingTracks > 0 || unknownAlbums > 0 ? " · Calculando tiempo del lote…" : ""));
    }
    updateBatchProgress();
    try {
      for (const album of selection) {
        if (session !== sessionId.current) return;
        try {
          if (action === "favorite") {
            if (!album.starred) await handleToggleStarAlbum(album, true, false);
            completed++;
            continue;
          }
          const tracks = await resolveAlbumSongs(album);
          const songs = tracks.filter(song => {
            if (seen.has(song.id)) return false;
            seen.add(song.id);
            return true;
          });
          if (session !== sessionId.current) return;
          if (action === "next") queue.push(...songs);
          else {
            const adjustment = songs.length - Math.max(0, album.songCount);
            estimatedTracks += adjustment;
            remainingTracks += adjustment;
            if (album.songCount <= 0) unknownAlbums--;
            updateBatchProgress();
            await Promise.allSettled(songs.map(async song => {
              try {
                await download(song, config?.downloadQuality);
                successfulTracks++;
              } catch {
                failures++;
              } finally {
                remainingTracks--;
                updateBatchProgress();
              }
            }));
            completed = successfulTracks;
            completedAlbums++;
            updateBatchProgress();
          }
        } catch {
          failures++;
          if (action === "download") {
            const count = Math.max(0, album.songCount);
            estimatedTracks -= count;
            remainingTracks -= count;
            if (album.songCount <= 0) unknownAlbums--;
            completedAlbums++;
            updateBatchProgress();
          }
        }
      }
      if (session !== sessionId.current) return;
      if (action === "next" && queue.length) await api.playNextSongs(queue);
      const result = action === "next" ? `${queue.length} canciones a continuación` :
        action === "favorite" ? `${completed} álbumes en favoritos` : `${completed} canciones descargadas`;
      showToast(failures ? `${result} · ${failures} errores` : result);
      if (!failures) setSelectedAlbums(null);
    } catch (error) {
      showToast(String(error));
    } finally {
      setAlbumBatchBusy(false);
      if (action === "download") setBatchProgress(null);
    }
  }

  async function resolveAlbumSongs(album: Album): Promise<Song[]> {
    if (albumDetail && albumDetail.album.id === album.id && albumDetail.songs.length > 0) {
      return albumDetail.songs;
    }
    const detail = await api.getAlbum(album.id);
    return detail.songs;
  }

  async function getContextSongIds(): Promise<string[]> {
    if (!contextMenu) return [];
    if (contextMenu.kind === "song" && contextMenu.song) {
      return [contextMenu.song.id];
    }
    if (contextMenu.kind === "album" && contextMenu.album) {
      const songs = await resolveAlbumSongs(contextMenu.album);
      return songs.map((s) => s.id);
    }
    return [];
  }

  function buildContextMenuItems(): ContextMenuItem[] {
    if (!contextMenu) return [];
    if (contextMenu.kind === "song" && contextMenu.song) {
      const song = contextMenu.song;
      return [
        {
          id: "play",
          label: "Reproducir ahora",
          icon: <Play className="h-3.5 w-3.5 fill-current" />,
          onClick: () => playSelection([song], 0),
        },
        {
          id: "download-song",
          label: saved.has(song.id) ? "Descargar de nuevo" : "Descargar",
          icon: <Download size={15}/>,
          onClick: async () => {
            try { await download(song,config?.downloadQuality); showToast("Descargada · "+song.title); }
            catch(e) { showToast(String(e)); }
          },
        },
        {
          id: "play-next",
          label: "Reproducir siguiente",
          icon: <ListEnd className="h-3.5 w-3.5" />,
          onClick: () => {
            api.playNextSongs([song]);
            showToast("Se reproducirá a continuación");
          },
        },
        {
          id: "enqueue",
          label: "Añadir a la cola",
          icon: <ListPlus className="h-3.5 w-3.5" />,
          onClick: () => {
            api.enqueueSong(song);
            showToast("Añadida a la cola");
          },
        },
        {
          id: "playlist",
          label: "Añadir a playlist…",
          icon: <ListMusic className="h-3.5 w-3.5" />,
          submenu: "playlist",
          dividerBefore: true,
        },
        {
          id: "star",
          label: song.starred ? "Quitar de favoritos" : "Añadir a favoritos",
          icon: (
            <Heart
              className={`h-3.5 w-3.5 ${song.starred ? "fill-pink-400 text-pink-400" : ""}`}
            />
          ),
          onClick: () => handleToggleStarSong(song),
        },
        {
          id: "goto-album",
          label: "Ir al álbum",
          icon: <Disc3 className="h-3.5 w-3.5" />,
          disabled: !song.albumId,
          dividerBefore: true,
          onClick: () => song.albumId && navigate({ type: "album", id: song.albumId }),
        },
        {
          id: "goto-artist",
          label: "Ir al artista",
          icon: <Mic className="h-3.5 w-3.5" />,
          disabled: !song.artistId,
          onClick: () => song.artistId && navigate({ type: "artist", id: song.artistId }),
        },
        {
          id: "lyrics",
          label: "Ver letras",
          icon: <Mic2 className="h-3.5 w-3.5" />,
          onClick: () => {
            if (playback.currentSong?.id !== song.id) {
              playSelection([song], 0);
            }
            setShowLyrics(true);
          },
        },
        {
          id: "copy",
          label: "Copiar Artista - Título",
          icon: <Copy className="h-3.5 w-3.5" />,
          dividerBefore: true,
          onClick: () =>
            copyText(`${song.artist} - ${song.title}`, "Copiado al portapapeles"),
        },
        {
          id: "info",
          label: "Info de audio",
          icon: <Info className="h-3.5 w-3.5" />,
          onClick: () => setInfoSong(song),
        },
      ];
    }

    if (contextMenu.kind === "album" && contextMenu.album) {
      const album = contextMenu.album;
      return [
        {
          id: "play-album",
          label: "Reproducir álbum",
          icon: <Play className="h-3.5 w-3.5 fill-current" />,
          onClick: () => handlePlayAlbum(album.id),
        },
        {
          id: "download-album",
          label: "Descargar álbum",
          icon: <Download size={15}/>,
          onClick: async () => {
            try { await downloadAlbum(await resolveAlbumSongs(album)); }
            catch(e) { showToast(String(e)); }
          },
        },
        {
          id: "shuffle-album",
          label: "Reproducir en aleatorio",
          icon: <Shuffle className="h-3.5 w-3.5" />,
          onClick: async () => {
            const songs = await resolveAlbumSongs(album);
            if (songs.length === 0) return;
            api.setShuffle(true);
            playSelection(songs, Math.floor(Math.random() * songs.length));
          },
        },
        {
          id: "play-next-album",
          label: "Reproducir siguiente",
          icon: <ListEnd className="h-3.5 w-3.5" />,
          onClick: async () => {
            const songs = await resolveAlbumSongs(album);
            if (songs.length === 0) return;
            api.playNextSongs(songs);
            showToast(`"${album.name}" se reproducirá a continuación`);
          },
        },
        {
          id: "enqueue-album",
          label: "Añadir álbum a la cola",
          icon: <ListPlus className="h-3.5 w-3.5" />,
          onClick: async () => {
            const songs = await resolveAlbumSongs(album);
            if (songs.length === 0) return;
            api.enqueueSongs(songs);
            showToast(`"${album.name}" añadido a la cola`);
          },
        },
        {
          id: "playlist-album",
          label: "Añadir álbum a playlist…",
          icon: <ListMusic className="h-3.5 w-3.5" />,
          submenu: "playlist",
          dividerBefore: true,
        },
        {
          id: "star-album",
          label: album.starred ? "Quitar de favoritos" : "Añadir a favoritos",
          icon: (
            <Heart
              className={`h-3.5 w-3.5 ${album.starred ? "fill-pink-400 text-pink-400" : ""}`}
            />
          ),
          onClick: () => handleToggleStarAlbum(album),
        },
        {
          id: "goto-artist-album",
          label: "Ir al artista",
          icon: <Mic className="h-3.5 w-3.5" />,
          disabled: !album.artistId,
          dividerBefore: true,
          onClick: () => album.artistId && navigate({ type: "artist", id: album.artistId }),
        },
        {
          id: "copy-album",
          label: "Copiar Artista - Álbum",
          icon: <Copy className="h-3.5 w-3.5" />,
          onClick: () =>
            copyText(`${album.artist} - ${album.name}`, "Copiado al portapapeles"),
        },
        {
          id: "delete-server-album",
          label: "Borrar del servidor…",
          icon: <Trash2 className="h-3.5 w-3.5 text-red-300" />,
          danger: true,
          dividerBefore: true,
          onClick: () => setDeleteAlbum(album),
        },
      ];
    }

    return [];
  }

  async function handleLogout() {
    sessionId.current++;
    resumeKey.current = null;
    await api.logout();
    clearMemoryCoverCache();
    setProgress("");
    setSaved(new Map());
    setShowConnect(false);
    setRemoteOutput(null);
    setShowSearch(false);
    setView({type:"home"});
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
          resumeKey.current = playbackStorageKey(status);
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
    { id: "downloads", label: "Descargas", icon: HardDrive },
    { id: "request", label: "Pedir", icon: Download },
  ];

  return (
    <div className="tinta-app flex h-full w-full flex-col bg-[#0B0B0F] text-white overflow-hidden">
      <div className="relative flex flex-1 overflow-hidden">
        {/* Sidebar (desktop) */}
        <aside
          className={`${
            sidebarOpen ? "w-[224px]" : "w-[78px]"
          } hidden md:flex shrink-0 flex-col border-r border-white/[0.06] bg-[#0F0F15]/90 backdrop-blur-2xl transition-[width] duration-200 select-none`}
        >
          {/* macOS traffic lights clearance & drag strip */}
          <div
            data-tauri-drag-region
            className={`flex shrink-0 items-center px-3 ${
              sidebarOpen
                ? "h-11 justify-end pt-2"
                : "justify-center pt-10 pb-2"
            }`}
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
                Explorar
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
                <div key={item.id}>
                  {sidebarOpen && (item.id === "albums" || item.id === "request") && (
                    <div className="px-2.5 pb-1 pt-5 text-[11px] font-semibold text-white/45">
                      {item.id === "albums" ? "Biblioteca" : "Servicios"}
                    </div>
                  )}
                <button
                  title={item.label}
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
                      { color: "rgb(var(--accent-rgb))" }
                    }
                  />
                  {sidebarOpen && <span className="truncate">{item.label}</span>}
                </button></div>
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
        <main className="tinta-main relative flex min-w-0 flex-1 flex-col overflow-x-hidden overflow-y-hidden bg-[#0B0B0F]">
          <div className="dynamic-glow pointer-events-none absolute inset-x-0 top-0 h-[340px]" />

          {/* Top Bar */}
          <header
            data-tauri-drag-region
            className="tinta-top relative z-10 flex h-12 shrink-0 items-center justify-between px-6"
          >
            <div className="flex items-center gap-1.5">
              <span className="mr-2 flex items-center gap-2 text-xl font-bold tracking-tight md:hidden">
                <Activity size={22} className="text-[rgb(var(--accent-rgb))]" aria-hidden="true"/> Pulse
              </span>
              {(history.length > 0 || forwardHistory.length > 0) && (
                <>
                  <button
                    onClick={goBack}
                    disabled={history.length === 0}
                    className="rounded-full bg-white/[0.07] p-1.5 text-white/70 transition hover:bg-white/[0.14] hover:text-white disabled:opacity-30 disabled:pointer-events-none"
                    title="Atrás (botón lateral del mouse / ⌘[)"
                  >
                    <ChevronLeft className="h-4 w-4" />
                  </button>
                  <button
                    onClick={goForward}
                    disabled={forwardHistory.length === 0}
                    className="rounded-full bg-white/[0.07] p-1.5 text-white/70 transition hover:bg-white/[0.14] hover:text-white disabled:opacity-30 disabled:pointer-events-none"
                    title="Adelante (botón lateral del mouse / ⌘])"
                  >
                    <ChevronRight className="h-4 w-4" />
                  </button>
                </>
              )}
            </div>
            <div className="flex min-w-0 items-center gap-2">
              <button type="button" aria-label="Ajustes" onClick={() => setShowSettings(true)}
                className="grid h-11 w-11 shrink-0 place-items-center rounded-full md:hidden"><MoreHorizontal size={22}/></button>
              {availableUpdate && (
                <button
                  type="button"
                  onClick={() => setShowSettings(true)}
                  className="flex items-center gap-1.5 rounded-full border border-emerald-400/25 bg-emerald-500/15 px-3 py-1 text-[11px] font-medium text-emerald-200 backdrop-blur-md transition hover:bg-emerald-500/25"
                >
                  <Download className="h-3 w-3" />
                  Actualización {availableUpdate.version} disponible
                </button>
              )}
              {playback.error && (
                <div className="min-w-0 max-w-md truncate rounded-full border border-red-500/25 bg-red-500/15 px-3 py-1 text-[11px] text-red-200 backdrop-blur-md">
                  {playback.error}
                </div>
              )}
            </div>
          </header>

          {/* Scrollable View Body */}
          <div className="tinta-body relative z-10 min-w-0 flex-1 overflow-x-hidden overflow-y-auto px-4 md:px-7 pb-8">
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
                {view.type === "home" && (
                  <div className="space-y-6 md:space-y-9">
                    <div>
                      <h1 className="text-3xl font-bold tracking-tight text-white">Inicio</h1>
                      <p className="mt-1 hidden text-sm text-white/45 md:block">
                        Tu música en alta fidelidad desde {connection.serverUrl}
                      </p>
                    </div>
                    <div className="tinta-resume grid grid-cols-[minmax(0,1fr)] gap-3 md:max-w-3xl md:grid-cols-2">
                      {playerState.currentSong && (
                        <button type="button" onClick={() => {
                            if (window.matchMedia("(min-width: 768px)").matches) {
                              if (!playerState.isPlaying) toggleActivePlayback();
                            } else setShowMobileNowPlaying(true);
                          }}
                          className="tinta-continue flex w-full items-center gap-3 rounded-2xl border border-white/10 bg-[rgb(var(--accent-rgb)/.10)] p-2.5 text-left">
                          <CoverArt coverId={playerState.currentSong.coverArt} alt="" size={96}
                            rounded="rounded-lg" className="h-11 w-11 shrink-0"/>
                          <span className="min-w-0 flex-1">
                            <strong className="block truncate text-sm">Continuar desde {formatDuration(playerState.positionSecs)}</strong>
                            <span className="block truncate text-xs text-white/55">{playerState.currentSong.title} · {playerState.currentSong.artist}</span>
                          </span>
                          <Play size={16} className="shrink-0 text-white/60"/>
                        </button>
                      )}
                      {resumePeer && resumePeer.deviceId !== outputId && (
                        <button type="button" onClick={async () => {
                          try { await bringHere(resumePeer); }
                          catch (error) { showToast(String(error)); }
                        }} className="tinta-continue flex w-full items-center gap-3 rounded-2xl border border-white/10 bg-white/[.04] p-2.5 text-left">
                          <CoverArt coverId={resumePeer.coverArt} alt="" size={96} rounded="rounded-lg" className="h-11 w-11 shrink-0"/>
                          <span className="min-w-0 flex-1">
                            <strong className="block truncate text-sm">Continuar desde {resumePeer.deviceName}</strong>
                            <span className="block truncate text-xs text-white/55">{resumePeer.title} · {formatDuration(currentPosition(resumePeer))}</span>
                          </span>
                          <Play size={16} className="shrink-0 text-white/60"/>
                        </button>
                      )}
                      {canRequest && <RequestStack jobs={requestActivity.jobs} onOpen={() => setShowRequests(true)}/>}
                    </div>

                    {home && (
                      <section className="md:hidden">
                        <div className="mb-3 flex items-center justify-between">
                          <h2 className="text-lg font-semibold">Álbumes</h2>
                          <button type="button" onClick={() => navigate({type:"albums"})}
                            className="min-h-10 text-xs font-medium text-[rgb(var(--accent-rgb))]">Ver todos</button>
                        </div>
                        <div className="grid grid-cols-2 gap-4">
                          {[...new Map([...home.recent, ...home.newest, ...home.frequent].map(album => [album.id, album])).values()].slice(0, 8).map(album => (
                            <button key={album.id} type="button" onClick={() => navigate({type:"album",id:album.id})}
                              className="min-w-0 text-left">
                              <CoverArt coverId={album.coverArt} alt="" size={260}
                                rounded="rounded-[10px]" className="aspect-square w-full"/>
                              <strong className="mt-1.5 block truncate text-sm">{album.name}</strong>
                              <span className="block truncate text-xs text-white/55">{album.artist}</span>
                            </button>
                          ))}
                        </div>
                      </section>
                    )}
                    <div className="hidden space-y-9 md:block">
                    {home && home.recent.length > 0 && (
                      <AlbumSection
                        title="Escuchados recientemente"
                        albums={home.recent}
                        onOpen={(id) => navigate({ type: "album", id })}
                        onPlay={handlePlayAlbum}
                        onOpenMenu={openAlbumMenu}
                      />
                    )}
                    {home && home.newest.length > 0 && (
                      <AlbumSection
                        title="Añadidos hace poco"
                        albums={home.newest}
                        onOpen={(id) => navigate({ type: "album", id })}
                        onPlay={handlePlayAlbum}
                        onOpenMenu={openAlbumMenu}
                      />
                    )}
                    {home && home.frequent.length > 0 && (
                      <AlbumSection
                        title="Más escuchados"
                        albums={home.frequent}
                        onOpen={(id) => navigate({ type: "album", id })}
                        onPlay={handlePlayAlbum}
                        onOpenMenu={openAlbumMenu}
                      />
                    )}
                    </div>
                  </div>
                )}

                {view.type === "albums" && (
                  <div className="space-y-6">
                    <h1 className="text-3xl font-bold tracking-tight text-white">
                      Álbumes
                    </h1>
                    <div className="flex flex-wrap items-center gap-2 text-sm">
                      <button type="button" disabled={albumBatchBusy || !albums.length}
                        onClick={() => setSelectedAlbums(selectedAlbums ? null : new Set())}
                        className="min-h-10 rounded-full bg-white/10 px-4">
                        {selectedAlbums ? "Salir de selección" : "Seleccionar"}
                      </button>
                      {selectedAlbums && <>
                        <button type="button" disabled={albumBatchBusy || !visibleAlbums.length}
                          className="min-h-10 rounded-full bg-white/10 px-4" onClick={() => {
                            const next = new Set(selectedAlbums);
                            const clear = visibleSelectedCount === visibleAlbums.length;
                            for (const album of visibleAlbums) {
                              if (clear) next.delete(album.id);
                              else next.add(album.id);
                            }
                            setSelectedAlbums(next);
                          }}>
                          {visibleSelectedCount === visibleAlbums.length && visibleAlbums.length > 0
                            ? "Deseleccionar visibles" : albumGenre ? "Seleccionar género" : "Seleccionar todos"}
                        </button>
                        <span aria-live="polite" className="text-white/60">{selectedAlbums.size} seleccionados</span>
                      </>}
                    </div>
                    {selectedAlbums && <div className="flex flex-wrap gap-2 text-sm">
                      {([["next", "Reproducir siguiente"], ["favorite", "Añadir a favoritos"], ["download", "Descargar"]] as const)
                        .map(([action, label]) => <button type="button" key={action}
                          disabled={albumBatchBusy || !selectedAlbums.size}
                          className="min-h-10 rounded-full bg-white/10 px-4 disabled:opacity-40"
                          onClick={() => void applyAlbumBatch(action)}>{label}</button>)}
                      {albumBatchBusy && <span role="status" className="self-center text-white/60">Procesando álbumes…</span>}
                    </div>}
                    <div className="flex flex-wrap gap-2">
                      {["", ...new Set(albums.map(a => a.genre?.trim() || "").filter(Boolean).sort())].map(g =>
                        <button key={g} aria-pressed={g === albumGenre} onClick={() => setAlbumGenre(g)}
                          className="rounded-full bg-white/10 px-4 py-2 text-xs aria-pressed:bg-white aria-pressed:text-black">{g || "Todos"}</button>)}
                    </div>
                    <AlbumGrid albums={visibleAlbums} renderAlbum={album => (
                        <AlbumCard
                          key={album.id}
                          downloaded={album.songCount>0 && albumCounts.get(album.id) === album.songCount}
                          album={album}
                          selected={selectedAlbums?.has(album.id)}
                          onSelect={selectedAlbums ? () => {
                            if (albumBatchBusy) return;
                            const next = new Set(selectedAlbums);
                            if (next.has(album.id)) next.delete(album.id);
                            else next.add(album.id);
                            setSelectedAlbums(next);
                          } : undefined}
                          onOpen={() =>
                            navigate({ type: "album", id: album.id })
                          }
                          onPlay={() => handlePlayAlbum(album.id)}
                          onOpenMenu={openAlbumMenu}
                        />
                    )} />
                  </div>
                )}

                {view.type === "album" && albumDetail && (
                  <div className="space-y-7">
                    <div
                      onContextMenu={(e) => {
                        e.preventDefault();
                        openAlbumMenu(albumDetail.album, e.clientX, e.clientY);
                      }}
                      className="flex flex-col sm:flex-row items-start sm:items-end gap-7 pt-2"
                    >
                      <CoverArt
                        coverId={albumDetail.album.coverArt}
                        alt={albumDetail.album.name}
                        size={600}
                        rounded="rounded-2xl"
                        className="h-48 w-48 sm:h-52 sm:w-52 shrink-0 shadow-[0_24px_64px_-12px_rgba(0,0,0,0.75)] ring-1 ring-white/10"
                      />
                      <div className="w-full min-w-0 sm:flex-1 space-y-2">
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
                        <div className="flex min-w-0 flex-wrap items-center gap-3 pt-3">
                          <button
                            onClick={() =>
                              albumDetail.songs.length > 0 &&
                              playSelection(albumDetail.songs, 0)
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
                              playSelection(albumDetail.songs, idx);
                            }}
                            className="flex items-center gap-2 rounded-full border border-white/10 bg-white/[0.07] px-5 py-2.5 text-sm font-medium text-white transition hover:bg-white/[0.13]"
                          >
                            <Shuffle className="h-4 w-4" />
                            Aleatorio
                          </button>
                          <button type="button"
                            onClick={() => handleToggleStarAlbum(albumDetail.album)}
                            aria-label={albumDetail.album.starred ? "Quitar álbum de favoritos" : "Añadir álbum a favoritos"}
                            aria-pressed={albumDetail.album.starred}
                            className="grid h-11 w-11 place-items-center rounded-full bg-white/[0.07] text-white/75 aria-pressed:text-[rgb(var(--accent-rgb))] md:hidden">
                            <Heart className={`h-5 w-5 ${albumDetail.album.starred ? "fill-current" : ""}`}/>
                          </button>
                          <button type="button"
                            disabled={!albumDetail.songs.length}
                            onClick={() => setDownloadSelection({title: albumDetail.album.name, songs: albumDetail.songs})}
                            aria-label="Descargar álbum"
                            className="grid h-11 w-11 place-items-center rounded-full bg-white/[0.07] text-white/75 disabled:opacity-30 md:hidden">
                            {albumDetail.songs.length > 0 && albumDetail.songs.every(song => saved.has(song.id)) ? "✓" : <Download className="h-5 w-5"/>}
                          </button>
                          <button
                            onClick={() => downloadAlbum(albumDetail.songs)}
                            title="Descargar álbum offline"
                            className="hidden md:flex h-10 w-10 items-center justify-center rounded-full border border-white/10 bg-white/[0.06] text-white/75 transition hover:bg-white/[0.14] hover:text-white"
                          >
                            {albumDetail.songs.length > 0 && albumDetail.songs.every(s => saved.has(s.id)) ? "✓" : <Download className="h-4 w-4" />}
                          </button>
                          <button
                            onClick={(e) => {
                              const rect = e.currentTarget.getBoundingClientRect();
                              openAlbumMenu(albumDetail.album, rect.left, rect.bottom + 6);
                            }}
                            title="Más opciones"
                            className="flex h-10 w-10 items-center justify-center rounded-full border border-white/10 bg-white/[0.06] text-white/75 transition hover:bg-white/[0.14] hover:text-white"
                          >
                            <MoreHorizontal className="h-4 w-4" />
                          </button>
                        </div>
                      </div>
                    </div>

                    <div className="space-y-0.5 border-t border-white/[0.06] pt-4">
                      {albumDetail.songs.map((song, idx) => (
                        <SongRow downloaded={saved.has(song.id)}
                          key={song.id}
                          song={song}
                          index={idx}
                          isCurrent={playback.currentSong?.id === song.id}
                          isPlaying={playback.isPlaying}
                          onPlay={() => playSelection(albumDetail.songs, idx)}
                          onToggleStar={handleToggleStarSong}
                          onEnqueue={(s) => api.enqueueSong(s)}
                          onOpenMenu={openSongMenu}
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
                      onOpenMenu={openAlbumMenu}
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
                          onClick={() => playSelection(starred.songs, 0)}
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
                    ) : (() => {
                      const genres = Array.from(
                        new Set(
                          starred.songs
                            .map((s) => s.genre?.trim())
                            .filter((g): g is string => Boolean(g))
                        )
                      ).sort();
                      const filtered =
                        favoriteGenre === "Todos"
                          ? starred.songs
                          : starred.songs.filter((s) => s.genre?.trim() === favoriteGenre);
                      return (
                        <div className="space-y-4">
                          {genres.length > 0 && (
                            <div className="flex flex-wrap gap-2">
                              {["Todos", ...genres].map((g) => {
                                const active = favoriteGenre === g;
                                return (
                                  <button
                                    key={g}
                                    type="button"
                                    onClick={() => setFavoriteGenre(g)}
                                    className={`rounded-full px-3.5 py-1 text-xs font-medium transition ${
                                      active
                                        ? "bg-white text-[#0B0B0F]"
                                        : "border border-white/10 bg-white/[0.05] text-white/70 hover:bg-white/[0.12] hover:text-white"
                                    }`}
                                  >
                                    {g}
                                  </button>
                                );
                              })}
                            </div>
                          )}
                          <div className="space-y-0.5">
                            {filtered.map((song, idx) => (
                              <SongRow downloaded={saved.has(song.id)}
                                key={song.id}
                                song={song}
                                index={idx}
                                showArtist
                                showCover
                                isCurrent={playback.currentSong?.id === song.id}
                                isPlaying={playback.isPlaying}
                                onPlay={() => playSelection(filtered, idx)}
                                onToggleStar={handleToggleStarSong}
                                onEnqueue={(s) => api.enqueueSong(s)}
                                onOpenMenu={openSongMenu}
                              />
                            ))}
                          </div>
                        </div>
                      );
                    })()}
                  </div>
                )}

                {view.type === "playlists" && (
                  <div className="space-y-6">
                    <h1 className="text-3xl font-bold tracking-tight text-white">
                      Tu biblioteca
                      <button aria-label="Crear playlist" className="ml-4" onClick={() => setCreating(!creating)}>+</button>
                      <button aria-label="Ajustes" className="float-right p-2" onClick={() => setShowSettings(true)}><Settings size={20}/></button>
                    </h1>
                    {creating && <form className="flex gap-2" onSubmit={async e => {
                      e.preventDefault();
                      const name = String(new FormData(e.currentTarget).get("name")).trim();
                      if (!name) return;
                      try { const pl = await api.createPlaylist(name,[]); setPlaylists(old => [...old,pl]); setCreating(false); }
                      catch(err) { showToast(String(err)); }
                    }}>
                      <input required name="name" className="min-w-0 flex-1 rounded-lg bg-white/10 p-3" placeholder="Nombre de la playlist"/>
                      <button>Crear</button>
                    </form>}
                    <div className="flex flex-wrap gap-2 md:hidden">
                      {navItems.slice(1).filter(t => t.id !== "playlists" && t.id !== "request").map(t =>
                        <button key={t.id} className="rounded-full bg-white/10 px-3 py-2 text-sm" onClick={() => navigate({type:t.id} as ViewState)}>{t.label}</button>)}
                    </div>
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
                              size={260}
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
                              playSelection(playlistDetail.songs, 0)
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
                        <SongRow downloaded={saved.has(song.id)}
                          key={`${song.id}-${idx}`}
                          song={song}
                          index={idx}
                          showArtist
                          isCurrent={playback.currentSong?.id === song.id}
                          isPlaying={playback.isPlaying}
                          onPlay={() =>
                            playSelection(playlistDetail.songs, idx)
                          }
                          onToggleStar={handleToggleStarSong}
                          onEnqueue={(s) => api.enqueueSong(s)}
                          onOpenMenu={openSongMenu}
                        />
                      ))}
                    </div>
                  </div>
                )}
                {view.type === "request" && (
                  <RequestView
                    initialQuery={view.query}
                    musicReqUrl={config?.musicReqUrl || ""}
                    onJobCompleted={refreshLibraryAfterDownload}
                  />
                )}
                {view.type === "downloads" && (
                  <DownloadsView
                    downloadQuality={config?.downloadQuality || "mp3_320"}
                    preferOffline={config?.preferOffline ?? true}
                    onChangeDownloadQuality={q => config && api.updateSettings(config.streamingQuality,config.lrclibEnabled,
                      config.scrobbleEnabled,undefined,undefined,q).then(setConfig).catch(e => showToast(String(e)))}
                    onTogglePreferOffline={v => config && api.updateSettings(config.streamingQuality,config.lrclibEnabled,
                      config.scrobbleEnabled,undefined,undefined,undefined,v).then(setConfig).catch(e => showToast(String(e)))}
                    onPlayQueue={(songs, idx) => playSelection(songs, idx)}
                    onStreamFlacFromServer={song => {
                      if (remoteOutput) showToast("Elige la calidad en el dispositivo de salida.");
                      else void playSelection([song], 0, 0, true);
                    }}
                  />
                )}
              </div>
            )}
          </div>
        </main>

        {/* Full-screen Lyrics Overlay */}
        {showLyrics && !showMobileNowPlaying && (
          <LyricsOverlay
            song={playerState.currentSong}
            positionSecs={playerState.positionSecs}
            onSeek={seconds => sendPlaybackControl("seek", () => api.seekTo(seconds), seconds)}
            onClose={() => setShowLyrics(false)}
            onAccent={applyAccent}
          />
        )}

        {/* Queue Drawer */}
        {showQueue && !remoteOutput && (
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
        playback={playerState}
        remote={Boolean(remoteOutput)}
        showLyrics={showLyrics}
        showQueue={showQueue}
        currentQuality={config?.streamingQuality || "original"}
        onSelectQuality={async (quality, applyNow) => {
          if (remoteOutput) return;
          try {
            const updated = await api.setQualityLive(quality, applyNow);
            setConfig(updated);
            showToast(
              applyNow
                ? "Cambiando calidad en vivo…"
                : "Calidad aplicada en la siguiente canción"
            );
          } catch (err) {
            showToast(typeof err === "string" ? err : String(err));
          }
        }}
        onTogglePause={toggleActivePlayback}
        onNext={() => sendPlaybackControl("next", api.nextTrack)}
        onPrev={() => sendPlaybackControl("prev", api.prevTrack)}
        onSeek={seconds => sendPlaybackControl("seek", () => api.seekTo(seconds), seconds)}
        onVolume={volume => sendPlaybackControl("volume", () => api.setVolume(volume), volume)}
        onToggleShuffle={() => { if (!remoteOutput) void api.setShuffle(!playback.shuffle); }}
        onCycleRepeat={(mode: RepeatMode) => { if (!remoteOutput) void api.setRepeat(mode); }}
        onToggleStar={handleToggleStarSong}
        onToggleLyrics={() => setShowLyrics((p) => !p)}
        onToggleQueue={remoteOutput ? undefined : () => setShowQueue((p) => !p)}
        onAccent={applyAccent}
        onOpenAlbum={(id) => navigate({ type: "album", id })}
        onOpenArtist={(id) => navigate({ type: "artist", id })}
        onOpenMobileNowPlaying={() => setShowMobileNowPlaying(true)}
        onOpenConnect={() => setShowConnect(true)}
      />

      {showMobileNowPlaying && (
        <MobileNowPlaying
          playback={playerState}
          currentQuality={config?.streamingQuality || "original"}
          onClose={() => { setShowLyrics(false); setShowMobileNowPlaying(false); }}
          onTogglePause={toggleActivePlayback}
          onNext={() => sendPlaybackControl("next", api.nextTrack)}
          onPrev={() => sendPlaybackControl("prev", api.prevTrack)}
          onSeek={seconds => sendPlaybackControl("seek", () => api.seekTo(seconds), seconds)}
          onToggleShuffle={() => { if (!remoteOutput) void api.setShuffle(!playback.shuffle); }}
          onCycleRepeat={(mode: RepeatMode) => { if (!remoteOutput) void api.setRepeat(mode); }}
          onToggleStar={handleToggleStarSong}
          showLyrics={showLyrics}
          onOpenSongContext={openSongContext}
          onToggleLyrics={() => setShowLyrics(value => !value)}
          onDownloadSong={song => setDownloadSelection({title: song.title, songs: [song]})}
          remote={Boolean(remoteOutput)}
          onSelectQuality={async (quality, applyNow) => {
            if (remoteOutput) return;
            try {
              const updated = await api.setQualityLive(quality, applyNow);
              setConfig(updated);
              showToast(
                applyNow
                  ? "Cambiando calidad en vivo…"
                  : "Calidad aplicada en la siguiente canción"
              );
            } catch (err) {
              showToast(typeof err === "string" ? err : String(err));
            }
          }}
          onAccent={applyAccent}
          onOpenConnect={() => setShowConnect(true)}
        />
      )}

      {downloadSelection && (
        <DownloadQualitySheet title={downloadSelection.title}
          initialQuality={config?.downloadQuality || "mp3_320"}
          onClose={() => setDownloadSelection(null)}
          onConfirm={(quality: StreamingQuality) => {
            const { songs } = downloadSelection;
            setDownloadSelection(null);
            void downloadAlbum(songs, quality);
          }}/>
      )}
      {showConnect && (
        <ConnectModal
          self={localOutput}
          output={remoteOutput}
          receiver={receiver}
          onReceiver={name => { setReceiver(name); if (name) setRemoteOutput(null); }}
          relayConfigured={Boolean(config?.musicReqUrl?.trim())}
          onSelect={selectOutput}
          onBringHere={bringHere}
          onClose={() => setShowConnect(false)}
        />
      )}

      {(remoteOutput || receiver) && (
        <button type="button" onClick={() => setShowConnect(true)}
          className="flex min-h-8 w-full shrink-0 items-center justify-end gap-2 bg-violet-400/15 px-4 text-xs font-medium text-violet-200">
          <MonitorSpeaker size={14} /> Salida en {remoteOutput?.deviceName ?? receiver?.name}
        </button>
      )}
      {(progress || batchProgress) && <div role="status" className="shrink-0 break-words bg-zinc-900 px-4 py-2 text-xs text-emerald-300">
        {batchProgress && <div>{batchProgress}</div>}
        {progress && <div className="text-white/70">{progress}</div>}
      </div>}
      {/* Mobile Bottom Tab Bar (< 768px) */}
      <nav className="tinta-tabs safe-bottom flex md:hidden shrink-0 items-center justify-around border-t border-white/[0.06] bg-[#0F0F15]/95 px-2 pt-1.5 pb-2 backdrop-blur-2xl">
        {[
          { id: "home", label: "Inicio", icon: Home, onClick: () => navigate({ type: "home" }) },
          { id: "search", label: "Buscar", icon: Search, onClick: () => setShowSearch(true) },
          { id: "playlists", label: "Biblioteca", icon: ListMusic, onClick: () => navigate({type:"playlists"}) },
          { id: "downloads", label: "Descargas", icon: Download, onClick: () => navigate({type:"downloads"}) },
        ].map((tab) => {
          const Icon = tab.icon;
          const active =
            (tab.id === "home" && !showSearch && view.type === "home") ||
            (tab.id === "search" && (showSearch || view.type === "request")) ||
            (tab.id === "downloads" && !showSearch && view.type === "downloads") ||
            (tab.id === "playlists" && !showSearch && !["home","request","downloads"].includes(view.type));
          return (
            <button
              key={tab.id}
              type="button"
              onClick={tab.onClick}
              className={`flex flex-col items-center gap-0.5 rounded-xl px-3 py-1 text-[10.5px] font-medium transition ${
                active ? "text-white" : "text-white/45"
              }`}
            >
              <Icon
                className="h-5 w-5"
                style={active ? { color: "rgb(var(--accent-rgb))" } : undefined}
              />
              <span>{tab.label}</span>
            </button>
          );
        })}
      </nav>

      {/* Cmd+K Search Modal */}
      {showSearch && (
        <CommandSearch
          canRequest={canRequest}
          initialQuery={searchPreset}
          jobs={requestActivity.jobs}
          jobsError={requestActivity.offline}
          jobsRevision={requestActivity.revision}
          onRequest={requestActivity.submit}
          onShowRequests={() => { setShowSearch(false); setSearchPreset(""); setShowRequests(true); }}
          historyKey={"pulse.search." + JSON.stringify([connection.serverUrl, connection.username])}
          onClose={() => { setShowSearch(false); setSearchPreset(""); }}
          onPlaySong={(songs, idx) => playSelection(songs, idx)}
          onOpenAlbum={(id) => navigate({ type: "album", id })}
          onOpenArtist={(id) => navigate({ type: "artist", id })}
        />
      )}

      {showRequests && (
        <RequestActivity jobs={requestActivity.jobs} offline={requestActivity.offline}
          onRetry={requestActivity.retry} onRemove={requestActivity.remove} onClose={() => setShowRequests(false)}
          onFind={title => { setShowRequests(false); setSearchPreset(title); setShowSearch(true); }}/>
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

      {/* Context Menu (... / right-click) */}
      {contextMenu && (
        <ContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          items={buildContextMenuItems()}
          playlists={playlists}
          onLoadPlaylists={async () => {
            const list = await api.getPlaylists();
            setPlaylists(list);
            return list;
          }}
          onSelectPlaylist={async (playlistId) => {
            const ids = await getContextSongIds();
            if (ids.length === 0) return;
            await api.addToPlaylist(playlistId, ids);
            showToast(
              ids.length === 1
                ? "Canción añadida a la playlist"
                : `${ids.length} canciones añadidas a la playlist`
            );
          }}
          onCreatePlaylist={async (name) => {
            const ids = await getContextSongIds();
            const pl = await api.createPlaylist(name, ids);
            setPlaylists((prev) => [...prev, pl]);
            showToast(`Playlist "${pl.name}" creada`);
          }}
          onClose={() => setContextMenu(null)}
        />
      )}

      {/* Song Audio Info Modal */}
      {infoSong && (
        <SongInfoModal song={infoSong} onClose={() => setInfoSong(null)} />
      )}

      {/* Delete from Server Modal (PIN-protected, never persisted) */}
      {deleteAlbum && (
        <DeleteServerModal
          album={deleteAlbum}
          onDeleted={(msg) => {
            showToast(msg);
            if (view.type === "album" && view.id === deleteAlbum.id) {
              navigate({ type: "albums" });
            }
            refreshLibraryAfterDownload();
          }}
          onClose={() => setDeleteAlbum(null)}
        />
      )}

      {/* Subtle Toast Feedback */}
      {toast && (
        <div className="pointer-events-none fixed bottom-[94px] left-1/2 z-50 -translate-x-1/2 rounded-full border border-white/10 bg-[#1B1B26]/95 px-4 py-1.5 text-xs font-medium text-white shadow-xl backdrop-blur-xl animate-fade-in">
          {toast}
        </div>
      )}
    </div>
  );
}

function AlbumSection({
  title,
  albums,
  onOpen,
  onPlay,
  onOpenMenu,
}: {
  title: string;
  albums: Album[];
  onOpen: (id: string) => void;
  onPlay: (id: string) => void;
  onOpenMenu: (album: Album, x: number, y: number) => void;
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
            onOpenMenu={onOpenMenu}
          />
        ))}
      </div>
    </section>
  );
}

function AlbumCard({
  downloaded, album, selected, onSelect,
  onOpen,
  onPlay,
  onOpenMenu,
}: {
  downloaded?: boolean;
  selected?: boolean;
  onSelect?: () => void;
  album: Album;
  onOpen: () => void;
  onPlay: () => void;
  onOpenMenu: (album: Album, x: number, y: number) => void;
}) {
  if (onSelect) return (
    <button type="button" onClick={onSelect} aria-pressed={selected}
      className="min-w-0 rounded-2xl border border-transparent p-2 text-left aria-pressed:border-[rgb(var(--accent-rgb))] aria-pressed:bg-white/10">
      <span className="relative block aspect-square">
        <CoverArt defer coverId={album.coverArt} alt="" size={260} rounded="rounded-xl" className="h-full w-full" />
        <span aria-hidden="true" className="absolute right-2 top-2 grid h-7 w-7 place-items-center rounded-full border border-white/70 bg-black/70">
          {selected ? "✓" : ""}
        </span>
      </span>
      <span className="mt-2 block truncate text-sm font-medium">{album.name}</span>
      <span className="block truncate text-xs text-white/55">{album.artist}</span>
    </button>
  );
  return (
    <div
      onClick={onOpen}
      onContextMenu={(e) => {
        e.preventDefault();
        onOpenMenu(album, e.clientX, e.clientY);
      }}
      className="group cursor-pointer rounded-2xl p-2 transition-colors hover:bg-white/[0.05]"
    >
      <div className="relative aspect-square w-full overflow-hidden rounded-xl shadow-[0_10px_28px_-10px_rgba(0,0,0,0.7)]">
        <CoverArt
          defer
          coverId={album.coverArt}
          alt={album.name}
          size={260}
          rounded="rounded-xl"
          className="h-full w-full transition-transform duration-300 group-hover:scale-[1.03]"
        />
        <button
          onClick={(e) => {
            e.stopPropagation();
            const rect = e.currentTarget.getBoundingClientRect();
            onOpenMenu(album, rect.right - 8, rect.bottom + 4);
          }}
          title="Más opciones"
          className="absolute right-2 top-2 flex h-7 w-7 items-center justify-center rounded-full bg-black/55 text-white/85 opacity-0 backdrop-blur-md transition hover:bg-black/75 hover:text-white group-hover:opacity-100"
        >
          <MoreHorizontal className="h-4 w-4" />
        </button>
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
          {downloaded && <span title="Descargado" className="text-emerald-400">✓ </span>}{album.name}
        </div>
        <div className="truncate text-xs text-white/45">
          {album.artist}
          {album.year ? ` · ${album.year}` : ""}
        </div>
      </div>
    </div>
  );
}
