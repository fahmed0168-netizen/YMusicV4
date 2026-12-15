package io.ymusic.android

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.SystemClock
import io.ymusic.player.PlayableItem
import io.ymusic.player.PlaybackState
import io.ymusic.player.Player
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.IOException
import java.net.Socket
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** Shares only YMusic on-demand YouTube playback while the explicit session is open. */
internal class PhoneFollowPublisher(private val context: Context, private val scope: CoroutineScope) {
    private var job: Job? = null
    private val mutableStatus = MutableStateFlow("Not connected")
    val status = mutableStatus.asStateFlow()
    private val mutableStarted = MutableStateFlow(false)
    val started = mutableStarted.asStateFlow()

    fun connect(code: String, player: Player) {
        val pairing = try {
            PhoneFollowWire.parse(code)
        } catch (error: IOException) {
            mutableStatus.value = error.message ?: "Invalid pairing code"
            return
        }
        if (mutableStarted.value) return
        mutableStarted.value = true
        mutableStatus.value = "Connecting over Wi-Fi…"
        job = scope.launch(Dispatchers.IO) {
            var until = SystemClock.elapsedRealtime() + 12_000
            var hadLink = false
            while (isActive && SystemClock.elapsedRealtime() < until) {
                var verified = false
                try {
                    wifiSocket().use { socket ->
                        socket.soTimeout = 2_500
                        socket.tcpNoDelay = true
                        socket.connect(pairing.address, 2_500)
                        val stream = PhoneFollowWire(DataInputStream(socket.getInputStream()), DataOutputStream(socket.getOutputStream()), pairing)
                        try {
                            send(stream, player)
                            stream.acknowledge()
                            hadLink = true
                            verified = true
                            mutableStatus.value = "Connected. The PC follows your YouTube tracks."
                            while (isActive) {
                                delay(350)
                                send(stream, player)
                            }
                        } finally {
                            if (!isActive) runCatching { stream.stop() }
                        }
                    }
                } catch (error: CancellationException) {
                    throw error
                } catch (_: Exception) {
                    if (!isActive) break
                    if (verified) until = SystemClock.elapsedRealtime() + 24_000
                    mutableStatus.value = if (hadLink) "Connection lost. Reconnecting…" else "Looking for the PC…"
                    delay(900)
                }
            }
            if (isActive) {
                mutableStarted.value = false
                mutableStatus.value = "Could not link. Check Wi-Fi and get a fresh code from the PC."
            }
        }
    }

    fun disconnect() {
        job?.cancel()
        job = null
        mutableStarted.value = false
        mutableStatus.value = "Not connected"
    }

    @Suppress("DEPRECATION")
    private fun wifiSocket(): Socket {
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val network = manager.allNetworks.firstOrNull {
            manager.getNetworkCapabilities(it)?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true
        } ?: throw IOException("Connect the phone to Wi-Fi first")
        return network.socketFactory.createSocket()
    }

    private fun send(wire: PhoneFollowWire, player: Player) {
        val track = player.queue.value.currentItem as? PlayableItem.YtMedia
        val progress = player.progress.value
        val status = player.status.value
        val video = track?.takeUnless { it.live || progress.isLive || status.live || player.config.value.speed != 1f }?.videoId
        val state = status.state as? PlaybackState.Prepared
        // The queue can change before the engine replaces its previous track's progress.
        val current = video != null && status.details?.videoId == video && state != null
        val playing = current && state.playWhenReady && !state.buffering && !state.ended
        wire.send(video.takeIf { current }, progress.positionMs, playing)
    }
}
