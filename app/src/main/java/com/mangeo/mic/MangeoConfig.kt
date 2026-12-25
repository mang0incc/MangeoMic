package com.mangeo.mic

import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * MainActivity ve MicService arasında paylaşılan canlı ayarlar.
 * Aynı process içinde çalıştıkları için Atomic* yeterli.
 */
object MangeoConfig {
    // Hassasiyet ×100 int olarak saklanır (AtomicInteger'da float yok).
    // Başlangıç: 0.70f
    private val sensStore = AtomicInteger(70)
    private val mutedStore = AtomicBoolean(false)

    var sensitivity: Float
        get() = sensStore.get() / 100f
        set(value) {
            sensStore.set((value * 100).toInt().coerceIn(0, 200))
        }

    var muted: Boolean
        get() = mutedStore.get()
        set(value) { mutedStore.set(value) }

    // Son ölçülen RTT (ms). MicService yazar, MainActivity okur.
    val latency = AtomicLong(0)
}