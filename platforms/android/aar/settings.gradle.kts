// SPDX-License-Identifier: MIT OR Apache-2.0
// The AAR is its own build so that the JVM build next door never needs the Android SDK or
// Google's Maven repository. It shares that build's version catalog and Gradle wrapper:
// `../gradlew -p aar assembleRelease`, or `make aar` from the repository root.
pluginManagement {
    repositories {
        google()
        gradlePluginPortal()
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
    versionCatalogs {
        create("libs") {
            from(files("../gradle/libs.versions.toml"))
        }
    }
}

rootProject.name = "wrasse-ffi"
