// NativeActivity loads the Rust library that `../build.sh` puts into
// target/android/jniLibs. The only Java is the receiver for alarms, which must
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
    sourceSets["main"].jniLibs.srcDir(output.resolve("jniLibs"))

    defaultConfig {
        applicationId = "io.soylent.stint"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        // From ../build.sh.
        versionName = providers.gradleProperty("stintVersion").getOrElse("dev")
    }
}
