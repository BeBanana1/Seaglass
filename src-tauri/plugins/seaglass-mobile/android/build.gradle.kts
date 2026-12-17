import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "dev.seaglass.mobile"
    compileSdk = 36

    defaultConfig {
        minSdk = 24
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
        // A Kotlin warning fails the build (#259), so CI's `android` job catches a new one (a
        // Media3 deprecation, say). This module only: `tauri-android`'s warnings are not ours.
        allWarningsAsErrors = true
    }
}

dependencies {
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation(project(":tauri-android"))
    // Foreground or not (gitea#147), to space out position updates; already pulled in by the app.
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    // Playback (gitea#24): first validated by the spike on the S21 with 1.5.1
    // (`spike/android/README.md`); 1.11.1 since #138, for its default dynamic scheduling.
    val media3 = "1.11.1"
    implementation("androidx.media3:media3-exoplayer:$media3")
    implementation("androidx.media3:media3-exoplayer-dash:$media3")
    implementation("androidx.media3:media3-session:$media3")
    // Scanning the PC remote's QR code (#115): Play services' own scanner screen, no camera
    // permission in the app.
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
}
