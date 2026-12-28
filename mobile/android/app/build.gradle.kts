// NativeActivity loads the Rust library that `../build.sh` puts into
// target/android/jniLibs/<build type>. The only Java is the receiver for alarms, which must
// be a class in the APK.
plugins {
    id("com.android.application")
}

val output = rootDir.resolve("../../target/android")
layout.buildDirectory = output.resolve("app")

android {
    namespace = "io.soylent.stint"
    compileSdk = 35
    // Built by the if-watch crate, part of libtt_mobile.so.
    packaging.jniLibs.excludes += "**/libif_watch.so"
    // Fails on JDK 25, and there is hardly any Java to check.
    lint.checkReleaseBuilds = false
    for (type in listOf("debug", "release")) {
        sourceSets[type].jniLibs.srcDir(output.resolve("jniLibs/$type"))
    }

    defaultConfig {
        applicationId = "io.soylent.stint"
        minSdk = 26
        targetSdk = 35
        // From ../build.sh.
        versionCode = providers.gradleProperty("stintBuild").getOrElse("1").toInt()
        versionName = providers.gradleProperty("stintVersion").getOrElse("dev")
    }

    // From scripts/package-android.sh; without a keystore, the debug key.
    buildTypes["release"].signingConfig = System.getenv("STINT_KEYSTORE")?.let { keystore ->
        signingConfigs.create("release") {
            storeFile = file(keystore)
            storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("ANDROID_KEY_ALIAS")
            keyPassword = storePassword
        }
    } ?: signingConfigs["debug"]
}
