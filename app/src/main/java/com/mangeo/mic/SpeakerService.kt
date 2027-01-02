package com.mangeo.mic

import android.app.*
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import kotlinx.coroutines.*
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.SocketTimeoutException

class SpeakerService : Service() {
    @Volatile
    private var isRunning = false
    private val job = SupervisorJob()
    private val scope = CoroutineScope(Dispatchers.IO + job)

    private val SPEAKER_PORT = 50008

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!isRunning) {
            isRunning = true
            startForegroundService()
            startReceiving()
        }
        return START_STICKY
    }

    private fun startForegroundService() {
        val channelId = "MangeoMicSpeakerChannel"
        val channel = NotificationChannel(
            channelId, "MangeoMic Speaker", NotificationManager.IMPORTANCE_LOW
        )
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)

        val notification = NotificationCompat.Builder(this, channelId)
            .setContentTitle("MangeoMic Speaker")
            .setContentText("Ses bilgisayardan alınıyor...")
            .setSmallIcon(android.R.drawable.ic_lock_silent_mode_off)
            .setOngoing(true)
            .build()

        startForeground(2, notification)
    }

    private fun startReceiving() {
        scope.launch {
            var socket: DatagramSocket? = null
            var audioTrack: AudioTrack? = null

            try {
                socket = DatagramSocket(SPEAKER_PORT)
                socket.soTimeout = 500

                val sampleRate = 44100
                val channelMask = AudioFormat.CHANNEL_OUT_STEREO
                val encoding = AudioFormat.ENCODING_PCM_16BIT
                val minBuf = AudioTrack.getMinBufferSize(sampleRate, channelMask, encoding)
                val bufferSize = (minBuf * 2).coerceAtLeast(16384)

                audioTrack = try {
                    AudioTrack.Builder()
                        .setAudioAttributes(
                            AudioAttributes.Builder()
                                .setUsage(AudioAttributes.USAGE_MEDIA)
                                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                                .build()
                        )
                        .setAudioFormat(
                            AudioFormat.Builder()
                                .setSampleRate(sampleRate)
                                .setEncoding(encoding)
                                .setChannelMask(channelMask)
                                .build()
                        )
                        .setBufferSizeInBytes(bufferSize)
                        .setTransferMode(AudioTrack.MODE_STREAM)
                        .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                        .build()
                } catch (e: Exception) {
                    Log.e("MangeoMic", "AudioTrack oluşturulamadı: ${e.message}")
                    isRunning = false
                    stopSelf()
                    return@launch
                }

                if (audioTrack.state != AudioTrack.STATE_INITIALIZED) {
                    Log.e("MangeoMic", "AudioTrack initialize edilemedi")
                    isRunning = false
                    stopSelf()
                    return@launch
                }

                audioTrack.play()

                val recvBuf = ByteArray(4096)
                var lastPacketTime = System.currentTimeMillis()

                while (isRunning) {
                    try {
                        val packet = DatagramPacket(recvBuf, recvBuf.size)
                        socket.receive(packet)

                        if (packet.length > 0) {
                            audioTrack.write(packet.data, 0, packet.length)
                            lastPacketTime = System.currentTimeMillis()
                        }
                    } catch (e: SocketTimeoutException) {
                        if (System.currentTimeMillis() - lastPacketTime > 5000) {
                            Log.e("MangeoMic", "Speaker: PC'den ses gelmiyor, kapatıyorum")
                            isRunning = false
                            break
                        }
                    } catch (e: Exception) {
                        Log.e("MangeoMic", "Speaker recv hata: ${e.message}")
                        if (System.currentTimeMillis() - lastPacketTime > 5000) {
                            isRunning = false
                            break
                        }
                    }
                }

            } catch (e: Exception) {
                Log.e("MangeoMic", "Speaker error: ${e.message}")
            } finally {
                try { audioTrack?.pause() } catch (_: Exception) {}
                try { audioTrack?.flush() } catch (_: Exception) {}
                try { audioTrack?.stop() } catch (_: Exception) {}
                try { audioTrack?.release() } catch (_: Exception) {}
                try { socket?.close() } catch (_: Exception) {}
                Log.d("MangeoMic", "Speaker service temizlendi")
                stopSelf()
            }
        }
    }

    override fun onDestroy() {
        isRunning = false
        job.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null
}