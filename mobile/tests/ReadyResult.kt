// Optional Linux probe. Run only in a bounded disposable JVM. This deliberately
// discards lowered results, including whole endpoints with synthetic identities.
import java.lang.ref.Reference
import java.nio.file.Files
import java.nio.file.Path
import kotlinx.coroutines.*
import uniffi.peerunlock_mobile.*

// Use the generated suspension loop and actual JNA calls. Interpose only at
// the native callback, before Kotlin can collect the result.
private suspend fun discard(future: Long, signal: Byte, status: Boolean = false) = coroutineScope {
    var frees = 0
    val waiter = launch {
        val owner = coroutineContext.job
        val gate = object : UniffiRustFutureContinuationCallback {
            override fun callback(data: Long, pollResult: Byte) {
                if (pollResult == signal) owner.cancel()
                uniffiRustFutureContinuationCallbackImpl.callback(data, pollResult)
            }
        }
        try {
            val session = uniffiRustCallAsync(
                future,
                { h, _, data ->
                    if (status) UniffiLib.ffi_peerunlock_mobile_rust_future_poll_rust_buffer(h, gate, data)
                    else UniffiLib.ffi_peerunlock_mobile_rust_future_poll_u64(h, gate, data)
                },
                { h, result ->
                    // A fast open can finish in its first poll. Collect and
                    // retire it normally if the requested Wake never occurred.
                    check(!status && signal == UNIFFI_RUST_FUTURE_POLL_WAKE)
                    UniffiLib.ffi_peerunlock_mobile_rust_future_complete_u64(h, result)
                },
                { h ->
                    if (status) UniffiLib.ffi_peerunlock_mobile_rust_future_free_rust_buffer(h)
                    else UniffiLib.ffi_peerunlock_mobile_rust_future_free_u64(h)
                    frees++
                },
                FfiConverterTypeClientSession::lift,
                ClientException.ErrorHandler,
            )
            session.shutdown()
            session.close()
        } finally {
            Reference.reachabilityFence(gate)
        }
    }
    waiter.join()
    check(frees == 1)
    waiter.isCancelled
}

private suspend fun sample(label: String) {
    delay(250)
    val sockets = Files.list(Path.of("/proc/self/fd")).use { entries ->
        entries.filter { fd ->
            runCatching { Files.readSymbolicLink(fd).toString().startsWith("socket:") }.getOrDefault(false)
        }.count()
    }
    println("$label sockets=$sockets")
}

fun main() = runBlocking {
    val seed = ByteArray(32) { 42 }
    try {
        repeat(4) {
            val session = openSession(seed, true, emptyList())
            session.shutdown()
            session.close()
        }
        sample("normal")
        suspend fun discardOpen(signal: Byte): Boolean {
            return discard(UniffiLib.uniffi_peerunlock_mobile_fn_func_open_session(
                FfiConverterTypeSecretBytes.lower(seed), FfiConverterBoolean.lower(true),
                FfiConverterSequenceString.lower(emptyList())), signal)
        }
        var pending = 0
        for (attempt in 1..16) {
            if (discardOpen(UNIFFI_RUST_FUTURE_POLL_WAKE)) pending++
            if (pending == 4) break
        }
        sample("pending x$pending")
        val session = openSession(seed, true, emptyList())
        val invalid = Server("invalid", null)
        check(runCatching { session.status(invalid) }.exceptionOrNull() is ClientException.InvalidPin)
        repeat(8) {
            val future = session.callWithHandle {
                UniffiLib.uniffi_peerunlock_mobile_fn_method_clientsession_status(
                    it, FfiConverterTypeServer.lower(invalid))
            }
            check(discard(future, UNIFFI_RUST_FUTURE_POLL_READY, status = true))
        }
        session.shutdown()
        session.close()
        sample("ready status error x8")
        repeat(2) {
            repeat(4) { check(discardOpen(UNIFFI_RUST_FUTURE_POLL_READY)) }
            sample("ready open x${4 * (it + 1)}")
        }
        delay(3000)
        sample("final")
    } finally {
        seed.fill(0)
    }
}
