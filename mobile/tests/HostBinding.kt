// Run with the generated source on a host JVM. The fixture is an unprivileged
// direct-only daemon with a disposable allowlisted client and no disk backend.
import java.net.DatagramSocket
import java.net.InetAddress
import java.nio.ByteBuffer
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.peerunlock_mobile.*

fun main(args: Array<String>) = runBlocking {
    val buffer = ByteBuffer.allocateDirect(32)
    generatePrivateKey(buffer)
    val generated = publicId(buffer)
    val seed = ByteArray(32) { 42 }
    buffer.put(seed).flip()
    check(publicId(buffer) != generated)
    val session = openSession(seed, true, emptyList())
    seed.fill(0)
    buffer.clear()
    repeat(buffer.capacity()) { buffer.put(0) }

    val server = Server(args[0], args[1])
    try {
        DatagramSocket(0, InetAddress.getByName("127.0.0.1")).use { silent ->
            val target = Server(generated, "127.0.0.1:${silent.localPort}")
            check(withTimeoutOrNull(100) { session.ping(target) } == null)
        }
        session.ping(server)
        check(session.status(server) == RequestStatus.Unavailable)
        val sample = byteArrayOf(0xff.toByte(), 0, 32)
        try {
            check(session.unlock(server, ByteArray(16), sample) == UnlockOutcome.UNAVAILABLE)
            check(runCatching { session.unlock(server, ByteArray(15), sample) }.exceptionOrNull()
                is ClientException.InvalidRequestId)
        } finally {
            sample.fill(0)
        }
        check(runCatching { session.ping(server.copy(serverId = generated)) }.exceptionOrNull()
            is ClientException.IdentityVerification)

        DatagramSocket(0, InetAddress.getByName("127.0.0.1")).use { silent ->
            val target = Server(generated, "127.0.0.1:${silent.localPort}")
            val alias = FfiConverterTypeClientSession.lift(session.uniffiCloneHandle())
            val read = async(start = CoroutineStart.UNDISPATCHED) {
                runCatching { alias.status(target) }.exceptionOrNull()
            }
            check(!read.isCompleted)
            alias.close() // The suspended method owns its own native reference.
            check(runCatching { alias.cancelPending() }.exceptionOrNull() is IllegalStateException)

            // Hold the read's continuation on this event loop until both waiters leave.
            repeat(2) {
                val waiter = launch(start = CoroutineStart.UNDISPATCHED) { session.shutdown() }
                check(!waiter.isCompleted)
                waiter.cancel()
            }
            check(read.await() is ClientException.Cancelled)
            session.shutdown()
            check(runCatching { session.status(server) }.exceptionOrNull() is ClientException.Cancelled)
        }
    } finally {
        session.shutdown()
        session.close()
    }
}
