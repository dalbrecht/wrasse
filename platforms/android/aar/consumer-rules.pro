# SPDX-License-Identifier: MIT OR Apache-2.0
# JNA and the generated binding are reached by reflection from native code; keep them whole.
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-keep class dev.wrasse.ffi.** { *; }
-dontwarn java.awt.**
