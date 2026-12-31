plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "app.ghosting"
    // Compose 1.13 needs android-37.1 (minor SDK release).
    compileSdk { version = release(37) { minorApiLevel = 1 } }

    defaultConfig {
        applicationId = "app.ghosting"
        minSdk = 26
        targetSdk = 36
        versionCode = 15
        versionName = "0.10.0"
        // Built by ../build-rust.ps1 into src/main/jniLibs.
        ndk { abiFilters += "arm64-v8a" }
    }

    // The key lives outside the project; ../release.ps1 asks for its password and passes both in.
    val keystore = System.getenv("GHOSTING_KEYSTORE")
    if (keystore != null) signingConfigs.create("own") {
        storeFile = file(keystore)
        storePassword = System.getenv("GHOSTING_KEY_PASSWORD")
        keyAlias = "ghosting"
        keyPassword = storePassword
    }

    buildTypes {
        // The emulator. Phones are arm64, and x86 would double the size of the download.
        debug { ndk { abiFilters += "x86_64" } }
        release {
            signingConfig = signingConfigs.findByName("own")
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets["main"].resources.srcDir("../../assets/stickers")
    buildFeatures { compose = true; buildConfig = true }
}

// AndroidX + JNA only: no Google Play Services, Firebase or analytics. Networking is done in Rust.
dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.activity:activity-compose:1.13.0")
    // Photos, video and QR codes (decoded in Rust). Extensions: the phone maker's own HDR and night processing, where there is any.
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-lifecycle:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    implementation("androidx.camera:camera-video:1.7.0")
    implementation("androidx.camera:camera-extensions:1.7.0")
    // Calls: the library browsers use, in the build that can encrypt every frame.
    implementation("io.github.webrtc-sdk:android:150.7871.10")
    // Quick unlock: a Keystore key released by the phone's PIN / fingerprint / face.
    implementation("androidx.fragment:fragment-ktx:1.9.1")
    implementation("androidx.biometric:biometric:1.4.0")
    // Full emoji list with skin tones and recents, offline.
    implementation("androidx.emoji2:emoji2-emojipicker:1.5.0")
    // Empty wake-up pings, through Google's push service or the user's own push app (ntfy etc.). The second one asks the
    // phone's Play services itself: no library of Google's comes along.
    implementation("org.unifiedpush.android:connector:3.3.6")
    implementation("org.unifiedpush.android:embedded-fcm-distributor:3.1.0")
    implementation("net.java.dev.jna:jna:5.19.1@aar")
}
