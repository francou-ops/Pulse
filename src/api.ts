import { invoke } from "@tauri-apps/api/core";
import type {
  Album,
  AlbumDetail,
  AppConfig,
  Artist,
  ArtistDetail,
  CacheStats,
  ConnectionStatus,
  CoverArtPayload,
  HomeData,
  LyricsPayload,
  MusicReqJob,
  MusicReqRequestBody,
  MusicReqRequestResponse,
  MusicReqSearchItem,
  PlaybackState,
  Playlist,
  PlaylistDetail,
  RepeatMode,
  SearchResults,
  ServerLibraryArtist,
  Song,
  StarredData,
  StreamingQuality,
} from "./types";

const MEMORY_COVER_LIMIT = 24;
const MEMORY_COVER_BYTES = 2 * 1024 * 1024;
const memoryCoverCache = new Map<string, CoverArtPayload>();
const pendingCovers = new Map<string, Promise<CoverArtPayload>>();
let memoryCoverBytes = 0;
let generation = 0;

function coverBytes(payload: CoverArtPayload): number {
  // Budget two bytes per UTF-16 code unit, independent of WebKit string compression.
  return 2 * payload.dataUrl.length;
}

export function clearMemoryCoverCache() {
  generation++;
  pendingCovers.clear();
  memoryCoverCache.clear();
  memoryCoverBytes = 0;
}

function loadCover(cacheKey: string, load: () => Promise<CoverArtPayload>): Promise<CoverArtPayload> {
  const currentGeneration = generation;
  const key = `${currentGeneration}_${cacheKey}`;
  const hit = memoryCoverCache.get(key);
  if (hit) {
    memoryCoverCache.delete(key);
    memoryCoverCache.set(key, hit);
    return Promise.resolve(hit);
  }

  const existing = pendingCovers.get(key);
  if (existing) return existing;
  const promise = load().then(payload => {
    const bytes = coverBytes(payload);
    if (currentGeneration !== generation || bytes > MEMORY_COVER_BYTES) return payload;
    for (const [oldestKey, oldest] of memoryCoverCache) {
      if (memoryCoverCache.size < MEMORY_COVER_LIMIT && memoryCoverBytes + bytes <= MEMORY_COVER_BYTES) break;
      memoryCoverCache.delete(oldestKey);
      memoryCoverBytes -= coverBytes(oldest);
    }
    memoryCoverCache.set(key, payload);
    memoryCoverBytes += bytes;
    return payload;
  }).finally(() => pendingCovers.delete(key));
  pendingCovers.set(key, promise);
  return promise;
}

export function fetchCoverArt(coverId: string, size = 480): Promise<CoverArtPayload> {
  return loadCover(`library_${size}_${coverId}`, () =>
    invoke<CoverArtPayload>("get_cover_art", { coverId, size }));
}

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  restoreSession: () => invoke<ConnectionStatus>("restore_session"),
  connectServer: (serverUrl: string, username: string, password: string) =>
    invoke<ConnectionStatus>("connect_server", {
      serverUrl,
      username,
      password,
    }),
  logout: () => invoke<void>("logout"),
  updateSettings: (
    streamingQuality: StreamingQuality,
    lrclibEnabled: boolean,
    scrobbleEnabled: boolean,
    musicReqUrl?: string,
    musicReqApiKey?: string,
    downloadQuality?: StreamingQuality,
    preferOffline?: boolean
  ) =>
    invoke<AppConfig>("update_settings", { downloadQuality, preferOffline,
      streamingQuality,
      lrclibEnabled,
      scrobbleEnabled,
      musicReqUrl,
      musicReqApiKey,
    }),
  setQualityLive: (streamingQuality: StreamingQuality, applyNow: boolean) =>
    invoke<AppConfig>("set_quality_live", {
      streamingQuality,
      applyNow,
    }),
  pingServer: () => invoke<string>("ping_server"),
  getHome: () => invoke<HomeData>("get_home"),
  getAlbums: (listType = "alphabeticalByName", size = 100, offset = 0) =>
    invoke<Album[]>("get_albums", { listType, size, offset }),
  getAlbum: (id: string) => invoke<AlbumDetail>("get_album", { id }),
  getArtists: () => invoke<Artist[]>("get_artists"),
  getArtist: (id: string) => invoke<ArtistDetail>("get_artist", { id }),
  getPlaylists: () => invoke<Playlist[]>("get_playlists"),
  getPlaylist: (id: string) => invoke<PlaylistDetail>("get_playlist", { id }),
  getStarred: () => invoke<StarredData>("get_starred"),
  toggleStar: (
    id: string,
    kind: "song" | "album" | "artist",
    starred: boolean
  ) => invoke<void>("toggle_star", { id, kind, starred }),
  searchLibrary: (query: string) =>
    invoke<SearchResults>("search_library", { query }),
  getLyrics: (song: Song) => invoke<LyricsPayload>("get_lyrics", { song }),
  getCacheStats: () => invoke<CacheStats>("get_cache_stats"),
  clearCache: async () => {
    clearMemoryCoverCache();
    await invoke<void>("clear_cache");
  },
  getPlaybackState: () => invoke<PlaybackState>("get_playback_state"),
  getSong: (id: string) => invoke<Song>("get_song", {id}),
  setPlaying: (playing: boolean) => invoke<void>("set_playing", {playing}),
  playQueue: (songs: Song[], startIndex: number, position?: number, original = false, paused = false) =>
    invoke<void>("play_queue", { songs, startIndex, position, original, paused }),
  playQueueIndex: (index: number) =>
    invoke<void>("play_queue_index", { index }),
  enqueueSong: (song: Song) => invoke<void>("enqueue_song", { song }),
  enqueueSongs: (songs: Song[]) => invoke<void>("enqueue_songs", { songs }),
  playNextSongs: (songs: Song[]) => invoke<void>("play_next_songs", { songs }),
  addToPlaylist: (playlistId: string, songIds: string[]) =>
    invoke<void>("add_to_playlist", { playlistId, songIds }),
  createPlaylist: (name: string, songIds: string[]) =>
    invoke<Playlist>("create_playlist", { name, songIds }),
  togglePause: () => invoke<void>("toggle_pause"),
  nextTrack: () => invoke<void>("next_track"),
  prevTrack: () => invoke<void>("prev_track"),
  seekTo: (seconds: number) => invoke<void>("seek_to", { seconds }),
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  setShuffle: (enabled: boolean) => invoke<void>("set_shuffle", { enabled }),
  setRepeat: (mode: RepeatMode) => invoke<void>("set_repeat", { mode }),
  removeFromQueue: (index: number) =>
    invoke<void>("remove_from_queue", { index }),
  moveQueueItem: (from: number, to: number) =>
    invoke<void>("move_queue_item", { from, to }),
  clearQueue: () => invoke<void>("clear_queue"),
  musicReqSearch: (query: string, itemType: "track" | "album") =>
    invoke<MusicReqSearchItem[]>("music_req_search", { query, itemType }),
  musicReqRequest: (body: MusicReqRequestBody) =>
    invoke<MusicReqRequestResponse>("music_req_request", { body }),
  musicReqJobs: () => invoke<MusicReqJob[]>("music_req_jobs"),
  musicReqDeleteJob: (jobId: string) =>
    invoke<void>("music_req_delete_job", { jobId }),
  musicReqAlbumTracks: (albumId: string) =>
    invoke<MusicReqSearchItem[]>("music_req_album_tracks", { albumId }),
  musicReqLibrary: () => invoke<ServerLibraryArtist[]>("music_req_library"),
  musicReqDeleteLibrary: (pin: string, path: string) =>
    invoke<void>("music_req_delete_library", { pin, path }),
  fetchRemoteImage: (url: string) =>
    loadCover(`remote_${url}`, () => invoke<CoverArtPayload>("fetch_remote_image", { url })),

  listDownloads: () => invoke<import("./types").DownloadedTrack[]>("list_downloads"),
  downloadSong: (song: Song, quality?: StreamingQuality) =>
    invoke<import("./types").DownloadedTrack>("download_song", { song, quality }),
  deleteDownload: (songId: string) =>
    invoke<void>("delete_download", { songId }),
  clearDownloads: () => invoke<void>("clear_downloads"),

  connectGetDevices: () =>
    invoke<Array<Record<string, unknown>>>("connect_get_devices"),
  connectSendCommand: (payload: Record<string, unknown>) =>
    invoke<void>("connect_send_command", { payload }),
};
