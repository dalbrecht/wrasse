// SPDX-License-Identifier: MIT OR Apache-2.0
// The Android library: the generated Kotlin binding plus libwrasse_ffi.so for each ABI, which
// `make aar` builds with cargo-ndk into src/main/jniLibs before assembling.
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.android)
}

android {
    namespace = "dev.wrasse.ffi"
    compileSdk = 36

    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
    }

    sourceSets.getByName("main") {
        // One copy of the binding: the JVM project's generated source.
        java.srcDir("../src/main/kotlin")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        allWarningsAsErrors.set(true)
    }
}

dependencies {
    // The Android build of JNA, with its native dispatch library for each ABI.
    implementation(libs.jna) {
        artifact {
            type = "aar"
        }
    }
}
