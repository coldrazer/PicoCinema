plugins {
    id("com.android.application") version "8.13.2"
}

android {
    namespace = "dev.coldrazer.picocinema"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        applicationId = "dev.coldrazer.picocinema"
        minSdk = 29
        targetSdk = 35
        versionCode = 5
        versionName = "0.4.1"
        ndk { abiFilters.add("arm64-v8a") }
    }
    androidResources { noCompress += "mp4" }
    sourceSets.getByName("main").jniLibs.srcDir(layout.buildDirectory.dir("rustJni"))
}

dependencies {
    implementation("org.khronos.openxr:openxr_loader_for_android:1.1.65")
}

val nativeBuild by tasks.registering(Exec::class) {
    workingDir(rootDir)
    commandLine("sh", "build-native.sh")
}
tasks.named("preBuild") { dependsOn(nativeBuild) }
