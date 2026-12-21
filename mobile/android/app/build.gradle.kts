import java.io.File

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.roborazzi)
}

// A versão do app vem do arquivo VERSION do repositório (D13 do design):
// versionCode = major*10000 + minor*100 + patch.
val repoRoot: File = rootProject.projectDir.resolve("../..").canonicalFile
val appVersion: String = repoRoot.resolve("VERSION").readText().trim()
val appVersionCode: Int = appVersion.split(".").map { it.toInt() }.let { (major, minor, patch) ->
    major * 10000 + minor * 100 + patch
}

// NDK fixado: o mesmo no CI e na máquina (D12).
val ndkVersionPinned = "29.0.14206865"

android {
    namespace = "app.omapasswd.android"
    compileSdk {
        version = release(37) { minorApiLevel = 2; sdkExtension = 25 }
    }
    ndkVersion = ndkVersionPinned

    defaultConfig {
        applicationId = "app.omapasswd.android"
        minSdk = 34
        targetSdk = 36
        versionName = appVersion
        versionCode = appVersionCode
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("main") {
            jniLibs.directories.add(layout.buildDirectory.dir("rust/jniLibs").get().asFile.path)
            kotlin.directories.add(layout.buildDirectory.dir("generated/uniffi").get().asFile.path)
        }
        // O FakeVaultClient serve aos testes na JVM e aos do emulador (D15).
        getByName("test") { kotlin.directories.add("src/sharedTest/java") }
        getByName("androidTest") { kotlin.directories.add("src/sharedTest/java") }
    }

    testOptions {
        unitTests.isIncludeAndroidResources = true
    }
}

kotlin {
    jvmToolchain(17)
}

// ---------------------------------------------------------------------------
// Rust: compila o omapasswd-ffi para os ABIs do app e gera os bindings Kotlin
// (D12 do design). Os dois saem em build/, nunca versionados.
// ---------------------------------------------------------------------------

val cargoProfile = providers.gradleProperty("omapasswd.cargoProfile").orElse("release")

val cargoNdkBuild by tasks.registering(Exec::class) {
    group = "rust"
    description = "Compila o omapasswd-ffi com cargo-ndk para arm64-v8a e x86_64."
    workingDir = repoRoot
    val out = layout.buildDirectory.dir("rust/jniLibs").get().asFile
    outputs.dir(out)
    inputs.files(fileTree(repoRoot.resolve("crates")) { include("**/*.rs", "**/Cargo.toml", "**/uniffi.toml") })
    inputs.file(repoRoot.resolve("Cargo.lock"))
    // O cargo-ndk acha o NDK por ANDROID_NDK_HOME; se não houver, usa o do SDK.
    if (System.getenv("ANDROID_NDK_HOME") == null) {
        environment("ANDROID_NDK_HOME", androidComponents.sdkComponents.ndkDirectory.get().asFile.path)
    }
    val profileArgs = if (cargoProfile.get() == "release") listOf("--release") else emptyList()
    commandLine(
        listOf("cargo", "ndk", "-t", "arm64-v8a", "-t", "x86_64", "-P", "34", "-o", out.path, "build", "-p", "omapasswd-ffi") + profileArgs,
    )
}

val cargoHostBuild by tasks.registering(Exec::class) {
    group = "rust"
    description = "Compila o omapasswd-ffi para a máquina, só para o uniffi-bindgen ler os metadados."
    workingDir = repoRoot
    inputs.files(fileTree(repoRoot.resolve("crates")) { include("**/*.rs", "**/Cargo.toml", "**/uniffi.toml") })
    outputs.file(repoRoot.resolve("target/debug/libomapasswd_ffi.so"))
    commandLine("cargo", "build", "-p", "omapasswd-ffi", "--features", "bindgen")
}

val uniffiBindings by tasks.registering(Exec::class) {
    group = "rust"
    description = "Gera os bindings Kotlin do omapasswd-ffi."
    dependsOn(cargoHostBuild)
    workingDir = repoRoot
    val out = layout.buildDirectory.dir("generated/uniffi").get().asFile
    inputs.file(repoRoot.resolve("target/debug/libomapasswd_ffi.so"))
    outputs.dir(out)
    doFirst { out.deleteRecursively() }
    commandLine(
        "cargo", "run", "-q", "-p", "omapasswd-ffi", "--features", "bindgen", "--bin", "uniffi-bindgen", "--",
        "generate", "--library", "target/debug/libomapasswd_ffi.so", "--language", "kotlin", "--no-format",
        "--out-dir", out.path,
    )
}

tasks.named("preBuild") { dependsOn(cargoNdkBuild, uniffiBindings) }

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material3.navigation.suite)
    implementation(libs.androidx.compose.material3.adaptive.layout)
    implementation(libs.androidx.compose.material3.adaptive.navigation)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.process)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.androidx.work.runtime)
    implementation(libs.androidx.camera.camera2)
    implementation(libs.androidx.camera.lifecycle)
    implementation(libs.androidx.camera.view)
    // Versão empacotada no APK: funciona sem os Google Play Services (D8).
    implementation(libs.mlkit.barcode.scanning)
    implementation("${libs.jna.get()}@aar")
    debugImplementation(libs.androidx.compose.ui.tooling)
    debugImplementation(libs.androidx.compose.ui.test.manifest)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.test.ext.junit)
    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation(libs.androidx.compose.ui.test.junit4)
    testImplementation(libs.androidx.compose.ui.test.accessibility)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(libs.roborazzi.junit.rule)

    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.compose.ui.test.accessibility)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.kotlinx.coroutines.test)
    androidTestImplementation(libs.androidx.test.core)
}

// As capturas de tela ficam versionadas ao lado dos testes (D15).
roborazzi {
    outputDir.set(file("src/test/screenshots"))
}
