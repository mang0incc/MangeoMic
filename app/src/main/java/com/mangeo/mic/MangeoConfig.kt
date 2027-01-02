package com.mangeo.mic

import android.content.Context
import java.net.Inet4Address
import java.net.NetworkInterface
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

object MangeoConfig {
    private val sensStore = AtomicInteger(70)
    private val mutedStore = AtomicBoolean(false)
    private var ctx: Context? = null

    fun init(context: Context) {
        ctx = context.applicationContext
    }

    var sensitivity: Float
        get() = sensStore.get() / 100f
        set(value) { sensStore.set((value * 100).toInt().coerceIn(0, 200)) }

    var muted: Boolean
        get() = mutedStore.get()
        set(value) { mutedStore.set(value) }

    val latency = AtomicLong(0)

    /** Telefonun Wi-Fi/Ethernet üzerindeki IPv4 adresini döner (yoksa null). */
    fun localIpv4(): String? {
        try {
            val ifaces = NetworkInterface.getNetworkInterfaces() ?: return null
            for (iface in ifaces) {
                if (!iface.isUp || iface.isLoopback) continue
                for (addr in iface.inetAddresses) {
                    if (addr is Inet4Address && !addr.isLoopbackAddress) {
                        val host = addr.hostAddress ?: continue
                        // 169.254.x.x (link-local) genelde işe yaramaz, atla
                        if (host.startsWith("169.254.")) continue
                        return host
                    }
                }
            }
        } catch (_: Exception) { }
        return null
    }
}