// SPDX-License-Identifier: MIT OR Apache-2.0
// The Kotlin binding over crates/wrasse-ffi, tested here on the JVM against the host build of the
// Rust library (`cargo build -p wrasse-ffi`). The separate build in aar/ packages the same
// sources with the Android libraries (`make aar`), so this one never needs the Android SDK.
plugins {
    alias(libs.plugins.kotlin.jvm)
    alias(libs.plugins.detekt)
    alias(libs.plugins.ktlint)
}

group = "dev.wrasse"
version = "0.0.0"

kotlin {
    jvmToolchain(21)
    compilerOptions {
        allWarningsAsErrors.set(true)
    }
}

dependencies {
    implementation(libs.jna)
    testImplementation(platform(libs.junit.bom))
    testImplementation(libs.junit.jupiter)
    testImplementation(libs.kotest.assertions)
    testImplementation(libs.kotlinx.serialization.json)
    testRuntimeOnly(libs.junit.platform.launcher)
}

// The generated binding is checked by the drift gate (`make ci-bindings`), not by the linters:
// it is UniFFI's code, and reformatting it would make every regeneration a diff.
val generatedBinding = "**/dev/wrasse/ffi/wrasse_ffi.kt"

ktlint {
    filter {
        exclude(generatedBinding)
    }
}

detekt {
    buildUponDefaultConfig = true
    config.setFrom(files("detekt.yml"))
}

tasks.withType<io.gitlab.arturbosch.detekt.Detekt>().configureEach {
    exclude(generatedBinding)
}

tasks.test {
    useJUnitPlatform()
    // JNA loads libwrasse_ffi from the Cargo target directory the Makefile builds into.
    val cargoTarget = System.getenv("CARGO_TARGET_DIR") ?: rootDir.resolve("../../target").path
    systemProperty("jna.library.path", file(cargoTarget).resolve("debug").path)
    // GoldenTest replays the repository's golden vectors. They are a declared input, so a changed
    // vector reruns the tests instead of reusing an up-to-date result.
    val conformance = rootDir.resolve("../../conformance").canonicalFile
    inputs.dir(conformance).withPropertyName("conformance").withPathSensitivity(PathSensitivity.RELATIVE)
    systemProperty("wrasse.conformance", conformance.path)
}
