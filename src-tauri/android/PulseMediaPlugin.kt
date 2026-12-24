package cl.pulse.app

import android.app.*
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.VolumeProvider
import android.media.MediaDescription
import android.media.MediaMetadata
import android.media.browse.MediaBrowser.MediaItem
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Bundle
import android.service.media.MediaBrowserService
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject
import java.util.concurrent.ConcurrentLinkedQueue

private object Player {
    var service: MediaPlaybackService? = null
    var state = JSONObject()
    var title = ""
    var artist = ""
    var art: Bitmap? = null
    var downloads = mutableListOf<MediaItem>()
    val notificationToken = java.util.UUID.randomUUID().toString()
    var tracks = mutableListOf<MediaItem>()
    val commands = ConcurrentLinkedQueue<JSObject>()
    fun send(action: String, value: Any? = null) {
        val target = state.optString("remoteId")
        if (action == "volume") commands.removeIf {
            it.optString("command") == "volume" && it.optString("target") == target
        }
        commands.add(JSObject().apply {
            put("command", action)
            put("value", value)
            if (target.isNotEmpty()) put("target", target)
        })
    }
}

@TauriPlugin(permissions = [
    Permission(alias = "nearby", strings = ["android.permission.NEARBY_WIFI_DEVICES"]),
    Permission(alias = "localNetwork", strings = ["android.permission.ACCESS_LOCAL_NETWORK"])
])
class PulseMediaPlugin(private val host: Activity) : Plugin(host) {
    override fun load(webView: WebView) {
        host.runOnUiThread {
            val activity = host as? ComponentActivity ?: return@runOnUiThread
            val content = activity.findViewById<android.view.View>(android.R.id.content)
            ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
                val safe = insets.getInsets(
                    WindowInsetsCompat.Type.statusBars() or WindowInsetsCompat.Type.displayCutout()
                )
                view.setPadding(safe.left, safe.top, safe.right, view.paddingBottom)
                insets
            }
            ViewCompat.requestApplyInsets(content)
            activity.onBackPressedDispatcher.addCallback(activity, object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    webView.evaluateJavascript("window.dispatchEvent(new Event('pulse-android-back'))", null)
                }
            })
        }
    }

    private fun networkPermission(): Pair<String, String>? = when {
        Build.VERSION.SDK_INT >= 37 && host.applicationInfo.targetSdkVersion >= 37 ->
            "localNetwork" to "android.permission.ACCESS_LOCAL_NETWORK"
        Build.VERSION.SDK_INT >= 33 ->
            "nearby" to "android.permission.NEARBY_WIFI_DEVICES"
        else -> null
    }

    @Command
    fun deviceName(call: Invoke) {
        val configured = android.provider.Settings.Global.getString(host.contentResolver, "device_name")
        val name = configured?.takeIf { it.isNotBlank() } ?: Build.MODEL
        call.resolve(JSObject().apply { put("name", name) })
    }

    @Command
    fun prepareDiscovery(call: Invoke) {
        host.runOnUiThread {
            val permission = networkPermission()
            if (permission != null &&
                host.checkSelfPermission(permission.second) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                requestPermissionForAlias(permission.first, call, "discoveryPermissionResult")
            } else {
                beginDiscovery(call)
            }
        }
    }

    @PermissionCallback
    fun discoveryPermissionResult(call: Invoke) {
        val permission = networkPermission()
        if (permission != null &&
            host.checkSelfPermission(permission.second) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            call.reject("Pulse necesita permiso de dispositivos cercanos o red local para buscar televisores. Puedes volver a intentarlo desde Salida de audio.")
            return
        }
        beginDiscovery(call)
    }

    private fun beginDiscovery(call: Invoke) {
        try {
            val wifi = host.applicationContext.getSystemService(android.net.wifi.WifiManager::class.java)
            val lock = wifi?.createMulticastLock("pulse:discovery")
            lock?.acquire()
            android.os.Handler(host.mainLooper).postDelayed({
                if (lock?.isHeld == true) lock.release()
            }, 12000)
            call.resolve(JSObject())
        } catch (error: SecurityException) {
            call.reject("Android bloqueó la búsqueda en la red local.")
        }
    }

    @Command
    fun artwork(call: Invoke) {
        val data = call.getArgs()
        val raw = Base64.decode(data.getString("image").substringAfter(','), Base64.DEFAULT)
        val bitmap = BitmapFactory.decodeByteArray(raw, 0, raw.size)
        host.runOnUiThread {
            if (Player.state.optString("id") == data.optString("id")) {
                Player.art = bitmap
                Player.service?.refresh(true)
            }
            call.resolve(JSObject())
        }
    }

    @Command
    fun syncPlayback(call: Invoke) {
        val data = call.getArgs()
        host.runOnUiThread {
            val previous = Player.state
            val changed = previous.optString("id") != data.optString("id")
            if (changed) {
                Player.title = data.optString("title")
                Player.artist = data.optString("artist")
                Player.art = null
            }
            data.optJSONArray("tracks")?.let { list ->
                Player.tracks = MutableList(list.length()) { i ->
                    val track = list.getJSONObject(i)
                    MediaItem(MediaDescription.Builder().setMediaId(track.getString("id"))
                        .setTitle(track.getString("title")).setSubtitle(track.getString("artist"))
                        .build(), MediaItem.FLAG_PLAYABLE)
                }
                Player.service?.notifyChildrenChanged("queue")
            }
            data.optJSONArray("downloads")?.let { list ->
                Player.downloads = MutableList(list.length()) { i ->
                    val track = list.getJSONObject(i)
                    MediaItem(MediaDescription.Builder().setMediaId("offline:" + track.getString("id"))
                        .setTitle(track.getString("title")).setSubtitle(track.getString("artist"))
                        .build(), MediaItem.FLAG_PLAYABLE)
                }
                Player.service?.notifyChildrenChanged("downloads")
                Player.service?.notifyChildrenChanged("library")
            }
            Player.state = data
            val playing = data.optBoolean("playing")
            if (playing && (!previous.optBoolean("playing") || Player.service == null)) {
                val intent = Intent(host, MediaPlaybackService::class.java)
                try {
                    if (Build.VERSION.SDK_INT >= 26) host.startForegroundService(intent)
                    else host.startService(intent)
                } catch (e: IllegalStateException) {
                    android.util.Log.w("Pulse", "Foreground playback unavailable", e)
                }
            }
            Player.service?.refresh(changed || previous.optBoolean("playing") != playing ||
                previous.optBoolean("loading") != data.optBoolean("loading"))
            call.resolve(Player.commands.poll() ?: JSObject())
        }
    }
}

class MediaPlaybackService : MediaBrowserService() {
    private lateinit var session: MediaSession
    private val channel = "pulse.playback"
    private var volumeProvider: VolumeProvider? = null
    private var volumeRoute = ""
    private var pendingVolumeUntil = 0L

    private fun updateVolumeRoute(data: JSONObject) {
        val destination = data.optString("remoteId")
        val volume = (100 * data.optDouble("volume", 1.0)).toInt().coerceIn(0, 100)
        if (destination != volumeRoute) {
            volumeRoute = destination
            pendingVolumeUntil = 0L
            if (destination.isEmpty()) {
                volumeProvider = null
                session.setPlaybackToLocal(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
            } else {
                val provider = object : VolumeProvider(VolumeProvider.VOLUME_CONTROL_ABSOLUTE, 100, volume) {
                    override fun onSetVolumeTo(value: Int) {
                        if (volumeRoute != destination) return
                        val adjusted = value.coerceIn(0, 100)
                        setCurrentVolume(adjusted)
                        pendingVolumeUntil = android.os.SystemClock.elapsedRealtime() + 2500
                        Player.send("volume", adjusted / 100.0)
                    }

                    override fun onAdjustVolume(direction: Int) {
                        if (direction == -1 || direction == 1) onSetVolumeTo(currentVolume + direction * 5)
                    }
                }
                volumeProvider = provider
                session.setPlaybackToRemote(provider)
            }
        }
        val provider = volumeProvider ?: return
        if (volume == provider.currentVolume || android.os.SystemClock.elapsedRealtime() >= pendingVolumeUntil) {
            provider.setCurrentVolume(volume)
            pendingVolumeUntil = 0L
        }
    }
    private var playbackLock: android.os.PowerManager.WakeLock? = null

    private fun keepPlayingInBackground(playing: Boolean) {
        if (playing && playbackLock == null) {
            val manager = getSystemService(android.os.PowerManager::class.java)
            playbackLock = manager.newWakeLock(android.os.PowerManager.PARTIAL_WAKE_LOCK, "Pulse:playback")
                .apply { acquire() }
        } else if (!playing) {
            playbackLock?.let { if (it.isHeld) it.release() }
            playbackLock = null
        }
    }
    override fun onCreate() {
        super.onCreate()
        Player.service = this
        if (Build.VERSION.SDK_INT >= 26) getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(channel,"Pulse",NotificationManager.IMPORTANCE_LOW))
        session = MediaSession(this,"Pulse")
        session.setCallback(object: MediaSession.Callback() {
            override fun onPlay() = Player.send("play")
            override fun onPause() = Player.send("pause")
            override fun onSkipToNext() = Player.send("next")
            override fun onSkipToPrevious() = Player.send("previous")
            override fun onSeekTo(pos: Long) = Player.send("seek", pos)
            override fun onPlayFromMediaId(id: String, extras: Bundle?) {
                if (id.startsWith("offline:")) Player.send("offline", id.removePrefix("offline:"))
                else Player.send("select", id)
            }
            override fun onStop() { onPause(); stopSelf() }
        })
        sessionToken = session.sessionToken
        session.isActive = true
        refresh(false)
    }

    override fun onGetRoot(pkg: String, uid: Int, hints: Bundle?): BrowserRoot? =
        if (pkg in setOf(packageName, "com.google.android.projection.gearhead", "com.google.android.carassistant",
                "com.android.systemui") && packageManager.getPackagesForUid(uid)?.contains(pkg) == true)
            BrowserRoot("library", null) else null

    override fun onLoadChildren(parent: String, result: Result<MutableList<MediaItem>>) {
        fun folder(id: String, title: String) = MediaItem(MediaDescription.Builder()
            .setMediaId(id).setTitle(title).build(), MediaItem.FLAG_BROWSABLE)
        result.sendResult(when (parent) {
            "library" -> mutableListOf(folder("queue", "Cola actual"), folder("downloads", "Descargas"))
            "queue" -> Player.tracks
            "downloads" -> Player.downloads
            else -> mutableListOf()
        })
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.getStringExtra("pulse.notificationToken") == Player.notificationToken) {
            intent?.action?.let { Player.send(it) }
        }
        refresh(true)
        return START_NOT_STICKY
    }

    fun refresh(notify: Boolean) {
        val data = Player.state
        updateVolumeRoute(data)
        keepPlayingInBackground(data.optBoolean("playing"))
        if (data.optString("id").isEmpty()) {
            session.setPlaybackState(PlaybackState.Builder().setState(PlaybackState.STATE_NONE, 0, 0f).build())
            stopForeground(true)
            stopSelf()
            return
        }
        val playing = data.optBoolean("playing")
        session.setPlaybackState(PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or
                PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_PLAY_FROM_MEDIA_ID)
            .setState(if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                data.optLong("position"), if (playing) 1f else 0f, android.os.SystemClock.elapsedRealtime()).build())
        session.setMetadata(MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE,Player.title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST,Player.artist)
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE,
                data.optString("outputName").takeIf { it.isNotEmpty() } ?: Player.artist)
            .putLong(MediaMetadata.METADATA_KEY_DURATION,data.optLong("duration"))
            .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART,Player.art).build())
        if (!notify) return
        fun control(action: String) = PendingIntent.getService(this,0,
            Intent(this,MediaPlaybackService::class.java).setAction(action)
                .putExtra("pulse.notificationToken", Player.notificationToken),PendingIntent.FLAG_IMMUTABLE)
        val builder = if (Build.VERSION.SDK_INT >= 26) Notification.Builder(this,channel) else Notification.Builder(this)
        val notification = builder.setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(Player.title).setContentText(Player.artist).setLargeIcon(Player.art)
            .setSubText(data.optString("outputName").takeIf { it.isNotEmpty() })
            .setContentIntent(PendingIntent.getActivity(this,0,Intent(this,MainActivity::class.java),PendingIntent.FLAG_IMMUTABLE))
            .setOngoing(playing).setOnlyAlertOnce(true)
            .addAction(android.R.drawable.ic_media_previous,"Anterior",control("previous"))
            .addAction(if (playing) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play,
                if (playing) "Pausa" else "Reproducir", control(if (playing) "pause" else "play"))
            .addAction(android.R.drawable.ic_media_next,"Siguiente",control("next"))
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0,1,2))
            .build()
        if (playing) startForeground(7,notification)
        else {
            stopForeground(false)
            getSystemService(NotificationManager::class.java).notify(7,notification)
        }
    }

    override fun onDestroy() {
        keepPlayingInBackground(false)
        Player.service = null
        session.release()
        super.onDestroy()
    }
}
