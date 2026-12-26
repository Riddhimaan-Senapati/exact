@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
package exact.android

internal const val EVENT_STREAMS = false
internal typealias StreamSlot = Any

internal inline fun eventStreams(
    owner: OwnerGate,
    crossinline later: (Runnable, Long) -> Boolean,
    crossinline forget: (Runnable) -> Unit,
    crossinline address: (String) -> String,
    crossinline handle: () -> Long,
    crossinline nowMs: () -> Long,
    crossinline onTurn: () -> Unit,
): StreamSlot? = null

internal inline fun StreamSlot.drain(handle: Long, nowMs: Long) {}
internal inline fun StreamSlot.wake() {}
internal inline fun StreamSlot.close() {}
