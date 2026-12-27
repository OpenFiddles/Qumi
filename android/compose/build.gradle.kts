// Qumi Compose build (v0.8). Official Material 3 setup per
// developer.android.com/develop/ui/compose/designsystems/material3:
// Compose BOM + androidx.compose.material3, dynamic color schemes
// on Android 12+ (API 31+), Ember fallback palette otherwise.
plugins {
    id("com.android.application") version "8.13.0" apply false
    id("org.jetbrains.kotlin.android") version "2.2.20" apply false
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.20" apply false
}
