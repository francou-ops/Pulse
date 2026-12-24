export type StreamingQuality =
  | "original"
  | "mp3_320"
  | "mp3_192"
  | "opus_160";

export type RepeatMode = "off" | "all" | "one";

export interface AppConfig {
  serverUrl: string | null;
  username: string | null;
  streamingQuality: StreamingQuality;
  lrclibEnabled: boolean;
  volume: number;
  scrobbleEnabled: boolean;
  musicReqUrl: string;
  downloadQuality?: StreamingQuality;
  preferOffline?: boolean;
}

export interface DownloadedTrack {
  song: Song;
  quality: StreamingQuality;
  qualityLabel: string;
  sizeBytes: number;
  downloadedAt: number;
}

export interface ConnectionStatus {
  connected: boolean;
  serverUrl: string | null;
  username: string | null;
  serverVersion: string | null;
  error: string | null;
}

export interface Song {
  id: string;
  title: string;
  artist: string;
  artistId: string | null;
  album: string;
  albumId: string | null;
  coverArt: string | null;
  duration: number;
  track: number | null;
  discNumber: number | null;
  year: number | null;
  suffix: string | null;
  bitRate: number | null;
  samplingRate: number | null;
  bitDepth: number | null;
  genre?: string | null;
  starred: boolean;
}

export interface Album {
  id: string;
  name: string;
  artist: string;
  artistId: string | null;
  coverArt: string | null;
  year: number | null;
  songCount: number;
  duration: number;
  genre: string | null;
  starred: boolean;
}

export interface AlbumDetail {
  album: Album;
  songs: Song[];
}

export interface Artist {
  id: string;
  name: string;
  coverArt: string | null;
  albumCount: number;
  starred: boolean;
}

export interface ArtistDetail {
  artist: Artist;
  albums: Album[];
}

export interface Playlist {
  id: string;
  name: string;
  comment: string | null;
  songCount: number;
  duration: number;
  coverArt: string | null;
}

export interface PlaylistDetail {
  playlist: Playlist;
  songs: Song[];
}

export interface HomeData {
  recent: Album[];
  newest: Album[];
  frequent: Album[];
}

export interface StarredData {
  songs: Song[];
  albums: Album[];
  artists: Artist[];
}

export interface SearchResults {
  songs: Song[];
  albums: Album[];
  artists: Artist[];
}

export interface LyricLine {
  timeMs: number;
  text: string;
}

export interface LyricsPayload {
  source: "navidrome" | "lrclib" | "none";
  synced: boolean;
  lines: LyricLine[];
  plain: string | null;
}

export interface CoverArtPayload {
  dataUrl: string;
  accentRgb: string;
}

export interface PlaybackState {
  currentSong: Song | null;
  queue: Song[];
  queueIndex: number;
  isPlaying: boolean;
  isLoading: boolean;
  positionSecs: number;
  durationSecs: number;
  volume: number;
  shuffle: boolean;
  repeat: RepeatMode;
  error: string | null;
  qualityLabel: string;
}

export interface CacheStats {
  coverCount: number;
  lyricsCount: number;
  totalBytes: number;
}

export interface MusicReqSearchItem {
  id: string;
  type: "track" | "album";
  title: string;
  artist: string;
  album: string;
  albumId?: string | null;
  year: number | null;
  durationSec: number;
  coverUrl: string | null;
  inLibrary?: boolean;
  libraryPath?: string | null;
}

export interface MusicReqRequestBody {
  type: "track" | "album";
  title: string;
  artist: string;
  album: string;
  year: number | null;
  durationSec: number;
  coverUrl: string | null;
  replace?: boolean;
  replacePath?: string;
}

export interface MusicReqRequestResponse {
  jobId: string;
  status: string;
}

export interface MusicReqJob {
  type?: "track" | "album";
  trackCount?: number;
  tracksDone?: number;
  jobId: string;
  title: string;
  artist: string;
  coverUrl: string | null;
  status: "queued" | "searching" | "downloading" | "tagging" | "done" | "error";
  progress: number;
  speedBytesSec: number;
  etaSec: number | null;
  errorMsg: string | null;
  retryCount: number;
}

export interface ServerLibraryItem {
  name: string;
  path: string;
  trackCount: number;
}

export interface ServerLibraryArtist {
  artist: string;
  items: ServerLibraryItem[];
}
