import java.io.File

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Same package + same debug keystore (when present) as the Java
// fallback build, so the Compose APK installs OVER the existing
// app and her brain in app storage is preserved. If
// ../../debug.keystore is absent, Gradle's default debug key is
// used and install-over will fail signature check — build the
// fallback once (build-apk.sh creates the keystore) or copy the
// existing keystore in; never uninstall to force it (that would
// delete her brain).
val sharedDebugKeystore = File(rootDir, "../debug.keystore")

android {
    namespace = "org.openfiddles.qumi"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "org.openfiddles.qumi"
        minSdk = 26
        targetSdk = 36
        versionCode = 11
        versionName = "1.0.0-rc1"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    signingConfigs {
        if (sharedDebugKeystore.exists()) {
            getByName("debug") {
                storeFile = sharedDebugKeystore
                storePassword = "android"
                keyAlias = "androiddebugkey"
                keyPassword = "android"
            }
        }
    }

    buildTypes {
        debug { isMinifyEnabled = false }
        release { isMinifyEnabled = false }
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlin {
        compilerOptions {
            jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        }
    }
    packaging {
        jniLibs { useLegacyPackaging = true } // libqq.so must extract executable
    }

    // Share the Java core (server/api/chat-store/permissions/
    // settings/service) with the fallback build; only the Java
    // MainActivity is replaced by the Compose MainActivity.kt.
    sourceSets {
        getByName("main") {
            // Shared Java core is synced (minus the Java
            // MainActivity, replaced by MainActivity.kt) by the
            // syncSharedSources task below; AGP source sets have
            // no per-file exclude.
            java.srcDirs("src/main/java", "build/generated/shared-src")
            res.srcDirs("../../app/res")
            jniLibs.srcDirs("../../app/lib")
            manifest.srcFile("src/main/AndroidManifest.xml")
        }
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2025.09.01")
    implementation(composeBom)
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.activity:activity-compose:1.11.0")
    debugImplementation("androidx.compose.ui:ui-tooling")
}

val syncSharedSources = tasks.register<Copy>("syncSharedSources") {
    from("../../app/src")
    into("build/generated/shared-src")
    exclude("org/openfiddles/qumi/MainActivity.java")
}
tasks.matching { it.name.startsWith("compile") && it.name.contains("Kotlin") }
    .configureEach { dependsOn(syncSharedSources) }
tasks.matching { it.name.startsWith("compile") && it.name.contains("Java") }
    .configureEach { dependsOn(syncSharedSources) }

// Sandboxes that block loopback worker-daemon connections:
// compile Java in-process instead of forking a worker.
tasks.withType<JavaCompile>().configureEach {
    options.isFork = false
}
