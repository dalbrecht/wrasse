// SPDX-License-Identifier: MIT OR Apache-2.0
package dev.wrasse.ffi

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.assertions.withClue
import io.kotest.matchers.collections.shouldNotBeEmpty
import io.kotest.matchers.shouldBe
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.File
import java.nio.file.Path

/**
 * Replays the language-neutral golden vectors in `conformance/` through the Kotlin binding, the
 * same files the Rust, Swift and TypeScript harnesses replay (`make golden`). It covers what the
 * facade exposes: config validation and the draft trace up to the finished report.
 */
class GoldenTest {
    @TempDir
    lateinit var queueDirectory: Path

    private val conformance = File(System.getProperty("wrasse.conformance"))

    private fun vectors(relative: String): List<Pair<String, JsonObject>> {
        val files =
            conformance
                .resolve(relative)
                .listFiles { file -> file.extension == "json" }
                .orEmpty()
                .sortedBy { it.name }
        withClue("no golden vectors in conformance/$relative") { files.shouldNotBeEmpty() }
        return files.map { file -> file.name to Json.parseToJsonElement(file.readText()).jsonObject }
    }

    /** The vector's config with `queue_dir` pointed at a real directory, which the binding opens. */
    private fun withQueueDirectory(config: JsonElement): String =
        JsonObject(config.jsonObject + ("queue_dir" to JsonPrimitive(queueDirectory.toString()))).toString()

    private fun JsonElement.text(key: String): String = jsonObject.getValue(key).jsonPrimitive.content

    private fun JsonElement.optionalText(key: String): String? = jsonObject[key]?.jsonPrimitive?.contentOrNull

    @Test
    fun `should accept every valid golden config`() {
        for ((name, vector) in vectors("config/valid")) {
            withClue(name) { Wrasse(withQueueDirectory(vector)).close() }
        }
    }

    @Test
    fun `should reject every invalid golden config naming its field`() {
        for ((name, vector) in vectors("config/invalid")) {
            val config = vector.getValue("config").toString()
            val error = withClue(name) { shouldThrow<WrasseException.Config> { Wrasse(config) } }
            val expected = vector.getValue("error")
            withClue(name) {
                error.code shouldBe expected.text("code")
                error.field shouldBe expected.optionalText("field")
            }
        }
    }

    @Test
    fun `should replay every golden draft trace to the same report`() {
        for ((name, vector) in vectors("drafts")) {
            withClue(name) {
                Wrasse(withQueueDirectory(vector.getValue("config"))).use { wrasse ->
                    val prepared = replay(wrasse, vector.getValue("steps").jsonArray.map { it.jsonObject })
                    val expected = vector.getValue("expected")
                    Json.parseToJsonElement(prepared.reportJson) shouldBe expected.jsonObject.getValue("report")
                    prepared.attachments
                        .last()
                        .bytes
                        .decodeToString() shouldBe expected.text("logs")
                }
            }
        }
    }

    private fun replay(
        wrasse: Wrasse,
        steps: List<JsonObject>,
    ): PreparedReport {
        var draft: ULong? = null
        for (step in steps) {
            when (val operation = step.text("op")) {
                "screen_changed" -> wrasse.screenChanged(step.text("route"))
                "log_line" -> wrasse.logLine(LogLevel.valueOf(step.text("level").uppercase()), step.text("message"))
                "begin_report" -> draft = wrasse.beginReport(step.getValue("trigger").toString())
                "attach" -> attach(wrasse, checkNotNull(draft), step)
                "submit" -> return wrasse.prepare(checkNotNull(draft), form(step.getValue("form").jsonObject))
                else -> error("unknown draft step $operation")
            }
        }
        error("the trace never submits")
    }

    private fun attach(
        wrasse: Wrasse,
        draft: ULong,
        step: JsonObject,
    ) {
        val kind = step.text("kind")
        val expectedError = step.optionalText("error")
        // `AttachmentType` has no `LOGS`: the binding cannot even express this call, which the
        // core refuses with `reserved_attachment_kind`.
        if (kind == "logs") {
            expectedError shouldBe "reserved_attachment_kind"
            return
        }
        val bytes =
            ByteArray(
                step
                    .getValue("bytes")
                    .jsonPrimitive.long
                    .toInt(),
            )
        val annotated = step["annotated"]?.jsonPrimitive?.booleanOrNull
        val type = AttachmentType.valueOf(kind.uppercase())
        val call = { wrasse.attach(draft, type, step.text("mime"), bytes, annotated) }
        if (expectedError == null) {
            call()
        } else {
            shouldThrow<WrasseException.Draft>(call).code shouldBe expectedError
        }
    }

    private fun form(form: JsonObject) =
        ReportForm(
            kind = form.text("kind"),
            severity = form.optionalText("severity")?.let { Severity.valueOf(it.uppercase()) },
            note = form.optionalText("note").orEmpty(),
            tags = form["tags"]?.jsonArray?.map { it.jsonPrimitive.content }.orEmpty(),
            includeLogs = form["include_logs"]?.jsonPrimitive?.booleanOrNull ?: false,
        )
}
