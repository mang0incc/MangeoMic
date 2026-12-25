package com.mangeo.mic

import android.Manifest
import android.app.*
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import kotlinx.coroutines.*
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.SocketTimeoutException
import java.nio.ByteBuffer
import java.nio.ByteOrder

class MicService : Service() {
    @Volatile
    private var isRunning = false
    private val job = SupervisorJob()
    private val scope = CoroutineScope(Dispatchers.IO + job)

    private val AUDIO_PORT = 50006

    // Protokol sabitleri
    private val HB_TAG_ANDROID = "MANGOVAR"   // Android → PC (16 byte)
    private val HB_TAG_PC      = "MANGOHI"    // PC → Android (15 byte)
    private val DISCONNECT_MSG = "MANGEO_BYE" // 10 byte

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val pcIp = intent?.getStringExtra("PC_IP") ?: return START_NOT_STICKY

        if (!isRunning) {
            isRunning = true
            startForegroundService()
            startStreaming(pcIp)
        }
        return START_STICKY
    }

    private fun startForegroundService() {
        val channelId = "MangeoMicChannel"
        val channel = NotificationChannel(
            channelId, "MangeoMic Active", NotificationManager.IMPORTANCE_LOW
        )
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)

        val notification = NotificationCompat.Builder(this, channelId)
            .setContentTitle("MangeoMic Aktif")
            .setContentText("Ses bilgisayara iletiliyor...")
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setOngoing(true)
            .build()

        startForeground(1, notification)
    }

    private fun startStreaming(pcIp: String) {
        scope.launch {
            var sendSocket: DatagramSocket? = null
            var receiveSocket: DatagramSocket? = null
            var recorder: AudioRecord? = null
            var lastHiReceivedTime = System.currentTimeMillis()
            var targetAddress: InetAddress? = null

            try {
                targetAddress = InetAddress.getByName(pcIp)

                // İki ayrı socket:
                //  - receiveSocket: 50006'da dinler (PC'den MANGOHI / MANGEO_BYE)
                //  - sendSocket: ephemeral porttan yollar (audio + MANGOVAR + MANGOHI echo)
                // Böylece heartbeat receive'i audio send'i bloklamaz.
                receiveSocket = DatagramSocket(AUDIO_PORT)
                receiveSocket.soTimeout = 100
                sendSocket = DatagramSocket()

                // ---- Heartbeat + RTT ----
                launch {
                    val receiveBuf = ByteArray(1024)
                    var lastHbSentTime = 0L

                    while (isRunning) {
                        val now = System.currentTimeMillis()
                        if (now - lastHbSentTime >= 500) {
                            try {
                                val hbBuf = ByteBuffer.allocate(16)
                                    .order(ByteOrder.LITTLE_ENDIAN)
                                    .put(HB_TAG_ANDROID.toByteArray())
                                    .putLong(now)
                                    .array()
                                sendSocket?.send(
                                    DatagramPacket(hbBuf, hbBuf.size, targetAddress, AUDIO_PORT)
                                )
                                lastHbSentTime = now
                            } catch (e: Exception) {
                                Log.w("MangeoMic", "HB gönderilemedi: ${e.message}")
                            }
                        }

                        try {
                            val receivePacket = DatagramPacket(receiveBuf, receiveBuf.size)
                            receiveSocket?.receive(receivePacket)
                            val data = receivePacket.data
                            val len = receivePacket.length

                            when {
                                // PC heartbeat → aynı ts ile echo
                                len == 16 && String(data, 0, 8) == HB_TAG_ANDROID -> {
                                    lastHiReceivedTime = System.currentTimeMillis()
                                    val ts = ByteBuffer.wrap(data, 8, 8)
                                        .order(ByteOrder.LITTLE_ENDIAN).long
                                    val reply = ByteBuffer.allocate(15)
                                        .order(ByteOrder.LITTLE_ENDIAN)
                                        .put(HB_TAG_PC.toByteArray())
                                        .putLong(ts)
                                        .array()
                                    try {
                                        sendSocket?.send(
                                            DatagramPacket(reply, reply.size, targetAddress, AUDIO_PORT)
                                        )
                                    } catch (_: Exception) {}
                                }
                                // Kendi MANGOVAR'ımızın echo'su → RTT
                                len == 15 && String(data, 0, 7) == HB_TAG_PC -> {
                                    lastHiReceivedTime = System.currentTimeMillis()
                                    val echoedTs = ByteBuffer.wrap(data, 7, 8)
                                        .order(ByteOrder.LITTLE_ENDIAN).long
                                    val rtt = System.currentTimeMillis() - echoedTs
                                    MangeoConfig.latency.set(rtt)
                                }
                                // PC bağlantıyı kesti
                                len == 10 && String(data, 0, 10) == DISCONNECT_MSG -> {
                                    Log.d("MangeoMic", "PC bağlantıyı kesti")
                                    isRunning = false
                                }
                            }
                        } catch (e: SocketTimeoutException) {
                            if (System.currentTimeMillis() - lastHiReceivedTime > 10000) {
                                Log.e("MangeoMic", "Bağlantı koptu: PC'den sinyal gelmiyor.")
                                isRunning = false
                            }
                        } catch (e: Exception) {
                            if (System.currentTimeMillis() - lastHiReceivedTime > 10000) {
                                Log.e("MangeoMic", "Bağlantı koptu: ${e.message}")
                                isRunning = false
                            }
                        }
                    }
                }

                // ---- Ses kayıt + gönderim ----
                // RECORD_AUDIO izni kontrolü — lint'in istediği explicit check
                if (ContextCompat.checkSelfPermission(
                        this@MicService,
                        Manifest.permission.RECORD_AUDIO
                    ) != PackageManager.PERMISSION_GRANTED
                ) {
                    Log.e("MangeoMic", "RECORD_AUDIO izni yok, yayın başlatılamıyor.")
                    isRunning = false
                    stopSelf()
                    return@launch
                }

                val sampleRate = 44100
                val minBufferSize = AudioRecord.getMinBufferSize(
                    sampleRate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT
                )
                val bufferSize = minBufferSize.coerceAtLeast(2048)

                // SecurityException'a karşı da savunma
                recorder = try {
                    AudioRecord(
                        MediaRecorder.AudioSource.MIC,
                        sampleRate,
                        AudioFormat.CHANNEL_IN_MONO,
                        AudioFormat.ENCODING_PCM_16BIT,
                        bufferSize
                    )
                } catch (e: SecurityException) {
                    Log.e("MangeoMic", "AudioRecord oluşturulamadı: ${e.message}")
                    isRunning = false
                    stopSelf()
                    return@launch
                }

                val shortBuffer = ShortArray(bufferSize / 2)

                if (recorder.state != AudioRecord.STATE_INITIALIZED) return@launch
                recorder.startRecording()

                while (isRunning) {
                    val read = recorder.read(shortBuffer, 0, shortBuffer.size)
                    if (read > 0 && isRunning) {
                        // Mute ise: sens=0 → sıfır örnekler gönderilir.
                        // Paket yine de yollanıyor (pacat buffer'ı underrun yapmasın).
                        // Hassasiyet canlı okunur (slider oynatınca anında yansır).
                        val sens = if (MangeoConfig.muted) 0f else MangeoConfig.sensitivity
                        val byteBuffer = ByteBuffer.allocate(read * 2)
                            .order(ByteOrder.LITTLE_ENDIAN)
                        for (i in 0 until read) { // SENI SEVIYORUM DENIZ!!!
                            val sample = (shortBuffer[i] * sens).toInt()
                                .coerceIn(-32768, 32767)
                            byteBuffer.putShort(sample.toShort())
                        } // MUHTEMELEN BUNU ASLA GORMEYECEKSIN DENIZ SENI COK SEVIYORUMMMM
                        val packet = DatagramPacket(
                            byteBuffer.array(), byteBuffer.array().size,
                            targetAddress, AUDIO_PORT
                        )
                        sendSocket.send(packet)
                    }
                }

            } catch (e: Exception) {
                Log.e("MangeoMic", "Yayın Hatası: ${e.message}")
            } finally {
                isRunning = false
                try {
                    val byeBytes = DISCONNECT_MSG.toByteArray()
                    val byePacket = DatagramPacket(
                        byeBytes, byeBytes.size, targetAddress, AUDIO_PORT
                    )
                    sendSocket?.send(byePacket)
                } catch (_: Exception) {}

                recorder?.apply {
                    if (state == AudioRecord.STATE_INITIALIZED) stop()
                    release()
                }
                sendSocket?.close()
                receiveSocket?.close()
                Log.d("MangeoMic", "Servis Temizlendi.")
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