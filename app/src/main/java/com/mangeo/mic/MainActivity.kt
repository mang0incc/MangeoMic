package com.mangeo.mic

import android.Manifest
import android.app.ActivityManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import com.mangeo.mic.ui.theme.MangeoMicTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.SocketTimeoutException

private const val DEB_LINK = "https://github.com/mang0incc/MangeoMic/releases/download/v2.0/mangeomic_0.3.0-1_amd64.deb"
private const val EXE_LINK = "https://github.com/mang0incc/MangeoMic/releases/download/v2.0/mangeomic.exe"

class MainActivity : ComponentActivity() {
    private val DISCOVER_MSG = "MANGEO_DISCOVER"
    private val HI_MSG = "MANGEO_HI"
    private val OK_MSG = "MANGEO_OK"
    private val PAIR_PORT = 3169

    private var isStreaming by mutableStateOf(false)
    private var isMatched by mutableStateOf(false)
    private var micSensitivity by mutableStateOf(MangeoConfig.sensitivity)
    private var isMuted by mutableStateOf(MangeoConfig.muted)

    private var currentLatency by mutableStateOf(0L)
    private val latencyHistory = mutableStateListOf<Float>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        MangeoConfig.init(this)

        setContent {
            MangeoMicTheme {
                val scope = rememberCoroutineScope()
                var hasPermission by remember {
                    mutableStateOf(
                        ContextCompat.checkSelfPermission(
                            this,
                            Manifest.permission.RECORD_AUDIO
                        ) == PackageManager.PERMISSION_GRANTED
                    )
                }
                val launcher = rememberLauncherForActivityResult(
                    ActivityResultContracts.RequestPermission()
                ) { hasPermission = it }

                val notifLauncher = rememberLauncherForActivityResult(
                    ActivityResultContracts.RequestPermission()
                ) { }

                LaunchedEffect(Unit) {
                    if (!hasPermission) launcher.launch(Manifest.permission.RECORD_AUDIO)

                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                        ContextCompat.checkSelfPermission(
                            this@MainActivity,
                            Manifest.permission.POST_NOTIFICATIONS
                        ) != PackageManager.PERMISSION_GRANTED
                    ) {
                        notifLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                    }
                }

                LaunchedEffect(isStreaming) {
                    if (isStreaming) {
                        while (isStreaming) {
                            delay(200)

                            val newLat = MangeoConfig.latency.get()
                            if (newLat > 0L && newLat != currentLatency) {
                                currentLatency = newLat
                                updateLatencyHistory(newLat.toFloat())
                            }

                            if (isMatched && !isServiceRunning()) {
                                isStreaming = false
                                isMatched = false
                                latencyHistory.clear()
                                currentLatency = 0
                                MangeoConfig.latency.set(0)
                                break
                            }
                        }
                    }
                }

                MangeoMicScreen(
                    isStreaming = isStreaming,
                    isMatched = isMatched,
                    sensitivity = micSensitivity,
                    isMuted = isMuted,
                    latency = currentLatency,
                    latencyHistory = latencyHistory,
                    onSensitivityChange = {
                        micSensitivity = it
                        MangeoConfig.sensitivity = it
                    },
                    onMuteToggle = {
                        isMuted = !isMuted
                        MangeoConfig.muted = isMuted
                    },
                    onToggle = {
                        if (hasPermission) {
                            if (!isStreaming) {
                                isStreaming = true
                                MangeoConfig.latency.set(0)
                                scope.launch(Dispatchers.IO) { startHandshakeProcess() }
                            } else {
                                stopMicService()
                                isStreaming = false
                                isMatched = false
                                latencyHistory.clear()
                                currentLatency = 0
                                MangeoConfig.latency.set(0)
                            }
                        } else {
                            launcher.launch(Manifest.permission.RECORD_AUDIO)
                        }
                    }
                )
            }
        }
    }

    private fun isServiceRunning(): Boolean {
        val manager = getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        for (service in manager.getRunningServices(Int.MAX_VALUE)) {
            if (MicService::class.java.name == service.service.className) {
                return true
            }
        }
        return false
    }

    private suspend fun startHandshakeProcess() {
        var pairSocket: DatagramSocket? = null
        try {
            pairSocket = DatagramSocket(PAIR_PORT)
            pairSocket.soTimeout = 1000
            val buffer = ByteArray(256)

            while (isStreaming && !isMatched) {
                val packet = DatagramPacket(buffer, buffer.size)
                try {
                    pairSocket.receive(packet)
                    val received = String(packet.data, 0, packet.length).trim()

                    if (received == DISCOVER_MSG) {
                        val reply = HI_MSG.toByteArray()
                        val replyPacket = DatagramPacket(reply, reply.size, packet.address, PAIR_PORT)
                        pairSocket.send(replyPacket)
                    } else if (received == OK_MSG) {
                        val pcIp = packet.address.hostAddress
                        isMatched = true
                        startMicService(pcIp)
                    }
                } catch (e: SocketTimeoutException) {
                    delay(500)
                } catch (e: Exception) {
                    e.printStackTrace()
                }
            }
        } catch (e: Exception) {
            e.printStackTrace()
            isStreaming = false
        } finally {
            pairSocket?.close()
        }
    }

    private fun updateLatencyHistory(newValue: Float) {
        latencyHistory.add(newValue)
        if (latencyHistory.size > 20) {
            latencyHistory.removeAt(0)
        }
    }

    private fun startMicService(pcIp: String?) {
        val intent = Intent(this, MicService::class.java).apply {
            putExtra("PC_IP", pcIp)
        }
        ContextCompat.startForegroundService(this, intent)
    }

    private fun stopMicService() {
        val intent = Intent(this, MicService::class.java)
        stopService(intent)
    }
}

@Composable
fun LatencyGraph(latencyHistory: List<Float>, modifier: Modifier = Modifier) {
    val color = MaterialTheme.colorScheme.primary
    Canvas(modifier = modifier) {
        if (latencyHistory.size < 2) return@Canvas

        val path = Path()
        val width = size.width
        val height = size.height
        val maxVal = (latencyHistory.maxOrNull() ?: 100f).coerceAtLeast(50f)
        val stepX = width / (latencyHistory.size - 1)

        latencyHistory.forEachIndexed { i, value ->
            val x = i * stepX
            val y = height - (value / maxVal * height)
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }

        drawPath(path = path, color = color, style = Stroke(width = 4.dp.toPx()))
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MangeoMicScreen(
    isStreaming: Boolean,
    isMatched: Boolean,
    sensitivity: Float,
    isMuted: Boolean,
    latency: Long,
    latencyHistory: List<Float>,
    onSensitivityChange: (Float) -> Unit,
    onMuteToggle: () -> Unit,
    onToggle: () -> Unit
) {
    val context = LocalContext.current
    val dynamicPrimary = MaterialTheme.colorScheme.primary
    val warningColor = Color(0xFFFFB100)

    // Telefonun kendi IP'si — bir kere hesapla, ağ değişirse uygulama yeniden açılınca güncellenir
    val myIp = remember { MangeoConfig.localIpv4() }

    // Alt kart açık/kapalı durumu — açıkken IP + linkler görünür
    var expanded by remember { mutableStateOf(false) }
    var dragAccum by remember { mutableStateOf(0f) }

    Column(
        modifier = Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        CenterAlignedTopAppBar(
            title = {
                Text(
                    stringResource(R.string.app_name),
                    style = MaterialTheme.typography.headlineMedium
                )
            }
        )

        Box(
            modifier = Modifier.fillMaxWidth().height(120.dp).padding(20.dp),
            contentAlignment = Alignment.Center
        ) {
            if (isMatched) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(
                        stringResource(R.string.latency_label, latency.toInt()),
                        style = MaterialTheme.typography.labelSmall
                    )
                    Spacer(modifier = Modifier.height(8.dp))
                    LatencyGraph(latencyHistory, Modifier.fillMaxSize())
                }
            } else {
                Text(
                    stringResource(R.string.waiting_connection),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Color.Gray
                )
            }
        }

        Spacer(modifier = Modifier.weight(1f))

        val statusText = when {
            !isStreaming -> stringResource(R.string.tap_to_start)
            isStreaming && !isMatched -> stringResource(R.string.waiting_pairing)
            else -> stringResource(R.string.paired_streaming)
        }

        val buttonColor = when {
            !isStreaming -> dynamicPrimary
            isStreaming && !isMatched -> warningColor
            else -> Color(0xFF4CAF50)
        }

        FilledIconButton(
            onClick = onToggle,
            modifier = Modifier.size(140.dp),
            colors = IconButtonDefaults.filledIconButtonColors(containerColor = buttonColor)
        ) {
            Icon(
                painter = painterResource(
                    id = if (isStreaming) android.R.drawable.ic_media_pause
                    else android.R.drawable.ic_btn_speak_now
                ),
                contentDescription = null,
                modifier = Modifier.size(70.dp),
                tint = Color.White
            )
        }

        Spacer(modifier = Modifier.height(32.dp))

        Text(
            text = statusText,
            style = MaterialTheme.typography.titleMedium,
            color = if (isStreaming && !isMatched) warningColor
            else MaterialTheme.colorScheme.onSurface
        )

        Spacer(modifier = Modifier.weight(1f))

        // ============================================================
        // ALT KART — kaydırılabilir
        //   Kapalı: sadece "Ses Seviyesi" + mute + slider
        //   Açık:   ek olarak IP adresi + .deb / .exe butonları
        // ============================================================
        val cardHeight: Dp = if (expanded) 320.dp else 160.dp
        val animatedHeight by animateDpAsState(
            targetValue = cardHeight,
            animationSpec = tween(durationMillis = 250),
            label = "cardHeight"
        )

        Card(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 12.dp)
                .height(animatedHeight)
                .pointerInput(Unit) {
                    detectVerticalDragGestures(
                        onDragStart = { dragAccum = 0f },
                        onDragEnd = {
                            if (dragAccum < -50f) expanded = true
                            else if (dragAccum > 50f) expanded = false
                            dragAccum = 0f
                        },
                        onVerticalDrag = { _, dragAmount ->
                            dragAccum += dragAmount
                        }
                    )
                },
            colors = CardDefaults.cardColors(
                containerColor = MaterialTheme.colorScheme.secondaryContainer
            )
        ) {
            Column(
                modifier = Modifier.fillMaxSize().padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                // Tutamaç (küçük gri çizgi)
                Box(
                    modifier = Modifier
                        .align(Alignment.CenterHorizontally)
                        .width(40.dp)
                        .height(4.dp)
                        .clip(RoundedCornerShape(2.dp))
                        .background(MaterialTheme.colorScheme.onSecondaryContainer.copy(alpha = 0.4f))
                )

                // ---- Ses Seviyesi (her zaman görünür) ----
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text(
                        stringResource(R.string.input_volume),
                        style = MaterialTheme.typography.labelLarge
                    )
                    Text(
                        stringResource(
                            R.string.percent_format,
                            (sensitivity * 100).toInt()
                        ),
                        style = MaterialTheme.typography.labelLarge
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    IconButton(onClick = onMuteToggle) {
                        Icon(
                            painter = painterResource(
                                id = if (isMuted) android.R.drawable.ic_lock_silent_mode
                                else android.R.drawable.ic_lock_silent_mode_off
                            ),
                            contentDescription = stringResource(
                                if (isMuted) R.string.unmute else R.string.mute
                            ),
                            tint = if (isMuted) Color(0xFFE53935)
                            else MaterialTheme.colorScheme.onSurface
                        )
                    }
                    Slider(
                        value = sensitivity,
                        onValueChange = onSensitivityChange,
                        valueRange = 0f..2f,
                        modifier = Modifier.weight(1f).alpha(if (isMuted) 0.5f else 1f),
                        enabled = !isMuted
                    )
                }

                // ---- Açıkken görünen kısım ----
                if (expanded) {
                    HorizontalDivider(
                        color = MaterialTheme.colorScheme.onSecondaryContainer.copy(alpha = 0.2f)
                    )

                    // Telefonun kendi IP'si (bilgi amaçlı)
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            stringResource(R.string.my_ip_label),
                            style = MaterialTheme.typography.labelLarge
                        )
                        Text(
                            text = myIp ?: stringResource(R.string.my_ip_unknown),
                            style = MaterialTheme.typography.bodyMedium
                        )
                    }

                    HorizontalDivider(
                        color = MaterialTheme.colorScheme.onSecondaryContainer.copy(alpha = 0.2f)
                    )

                    // Paket linkleri
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        OutlinedButton(
                            onClick = {
                                val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE)
                                        as ClipboardManager
                                clipboard.setPrimaryClip(
                                    ClipData.newPlainText("MangeoMic .deb", DEB_LINK)
                                )
                                Toast.makeText(
                                    context,
                                    R.string.link_copied,
                                    Toast.LENGTH_SHORT
                                ).show()
                            },
                            modifier = Modifier.weight(1f)
                        ) {
                            Text(stringResource(R.string.deb_package))
                        }

                        OutlinedButton(
                            onClick = {
                                val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE)
                                        as ClipboardManager
                                clipboard.setPrimaryClip(
                                    ClipData.newPlainText("MangeoMic .exe", EXE_LINK)
                                )
                                Toast.makeText(
                                    context,
                                    R.string.link_copied,
                                    Toast.LENGTH_SHORT
                                ).show()
                            },
                            modifier = Modifier.weight(1f)
                        ) {
                            Text(stringResource(R.string.exe_package))
                        }
                    }
                }
            }
        }
    }
}