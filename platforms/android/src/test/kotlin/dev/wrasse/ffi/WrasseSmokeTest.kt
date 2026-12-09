// SPDX-License-Identifier: MIT OR Apache-2.0
package dev.wrasse.ffi

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.shouldBe
import io.kotest.matchers.shouldNotBe
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.net.ServerSocket
import java.nio.file.Path

/** Every exported symbol, called through the generated Kotlin binding and the native library. */
class WrasseSmokeTest {
    @TempDir
    lateinit var queueDirectory: Path

    private fun closedEndpoint(): String = ServerSocket(0).use { socket -> "http://127.0.0.1:${socket.localPort}/" }

    private fun config(endpoint: String = closedEndpoint()): String =
        """
        {
          "endpoint": "$endpoint",
          "app": {"id": "awayteam", "version": "1.4.0", "build": "212", "commit": "9f2c1ab", "channel": "testflight"},
          "tester_token": "tester-token-0123456789",
          "queue_dir": "${queueDirectory.toString().replace("\\", "\\\\")}"
        }
        """.trimIndent()

    private fun trigger(id: String = REPORT_ID): String =
        """
        {
          "now": "$NOW",
          "id": "$id",
          "platform": {
            "os": "android", "os_version": "16", "device": "Pixel 10", "locale": "en-US",
            "screen": {"w": 412, "h": 915, "scale": 2.625, "orientation": "portrait"},
            "theme": "light"
          },
          "state": {"contact": "ann@example.com"}
        }
        """.trimIndent()

    private fun bug() =
        ReportForm(
            kind = "bug",
            severity = Severity.ANNOYING,
            note = "Card overlaps the tab bar",
            tags = listOf("layout"),
            includeLogs = true,
        )

    @Test
    fun `should record and queue a report while the server is unreachable`() {
        Wrasse(config()).use { wrasse ->
            wrasse.screenChanged("trip/abc")
            wrasse.logLine(LogLevel.INFO, "loaded trip abc")
            val draft = wrasse.beginReport(trigger())
            wrasse.attach(draft, AttachmentType.SCREENSHOT, "image/png", byteArrayOf(1, 2, 3), true)

            val submitted = wrasse.submit(draft, bug())
            submitted.reportId shouldBe REPORT_ID
            submitted.dropped.shouldBeEmpty()
            wrasse.queueLen() shouldBe 1u

            val flushed = wrasse.flushQueue(NOW)
            flushed.sent.shouldBeEmpty()
            flushed.remaining shouldBe 1u
            flushed.retryAt shouldNotBe null
        }
    }

    @Test
    fun `should discard a draft so it can no longer be submitted`() {
        Wrasse(config()).use { wrasse ->
            val draft = wrasse.beginReport(trigger())
            wrasse.discard(draft)
            val error = shouldThrow<WrasseException.Draft> { wrasse.submit(draft, bug()) }
            error.code shouldBe "unknown_draft"
        }
    }

    @Test
    fun `should name the config field at fault`() {
        val error = shouldThrow<WrasseException.Config> { Wrasse(config(endpoint = "ftp://wrasse.example.com")) }
        error.code shouldBe "invalid"
        error.field shouldBe "endpoint"
    }

    @Test
    fun `should reject a time that is not RFC 3339`() {
        Wrasse(config()).use { wrasse ->
            val error = shouldThrow<WrasseException.Queue> { wrasse.flushQueue("yesterday") }
            error.code shouldBe "invalid_time"
        }
    }

    private companion object {
        const val REPORT_ID = "01JF3K8Z9Q4V7M2N5P6R8T0W1X"
        const val NOW = "2026-12-08T23:41:07Z"
    }
}
