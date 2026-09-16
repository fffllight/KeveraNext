import java.util.Properties
import java.security.MessageDigest

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

android {
    namespace = "com.ss.kevera_next"
    compileSdk = 37
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        // TODO: Specify your own unique Application ID (https://developer.android.com/studio/build/application-id.html).
        applicationId = "com.ss.kevera_next"
        // You can update the following values to match your application needs.
        // For more information, see: https://flutter.dev/to/review-gradle-config.
        minSdk = 37
        targetSdk = 37
        // Uses the version code from pubspec.yaml. When using split APKs, 1000 * ABI_VERSION
        // is added automatically by Flutter. (https://developer.android.com/studio/build/configure-apk-splits#configure-APK-versions)
        // You can force using the value of versionCode by specifying the `-P force-version-code-ignoring-abi=true`
        // flag during build.
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    // Release signing identity lives outside version control: android/key.properties
    // plus android/app/kevera-next-release.jks, both gitignored. See README.
    val keystorePropertiesFile = rootProject.file("key.properties")
    val keystoreProperties = Properties()
    if (keystorePropertiesFile.exists()) {
        // UTF-8, not Properties.load(InputStream) — that one decodes ISO-8859-1 and
        // turns any non-ASCII password into mojibake.
        keystorePropertiesFile.reader(Charsets.UTF_8).use { keystoreProperties.load(it) }
    }

    signingConfigs {
        create("release") {
            if (keystorePropertiesFile.exists()) {
                // Resolved against android/ (where key.properties lives), not
                // android/app/ — file() inside the :app module would do the latter.
                storeFile = rootProject.file(keystoreProperties["storeFile"] as String)
                storePassword = keystoreProperties["storePassword"] as String
                keyAlias = keystoreProperties["keyAlias"] as String
                keyPassword = keystoreProperties["keyPassword"] as String
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            proguardFiles("proguard-rules.pro")
            signingConfig = if (keystorePropertiesFile.exists()) {
                signingConfigs.getByName("release")
            } else {
                // Without the keystore an unsigned APK cannot be sideloaded at all, so
                // fall back to the debug key like Flutter's template does. Warn loudly:
                // such an APK must never be distributed.
                logger.warn("android/key.properties missing — release APK will be signed with the DEBUG key.")
                signingConfigs.getByName("debug")
            }
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}

dependencies {
    implementation("org.mozilla.geckoview:geckoview:155.0.20260903215306")
    testImplementation("junit:junit:4.13.2")
}

// Fingerprint bundled source assets once at build time, including debug builds
// whose versionCode is unchanged. Runtime only reads this small manifest.
val tavernAssetSource = layout.projectDirectory.dir("src/main/assets")
val tavernAssetManifest = layout.buildDirectory.dir("generated/tavernAssets")
val prepareTavernAssetManifest = tasks.register("prepareTavernAssetManifest") {
    val bundled = fileTree(tavernAssetSource) {
        include("tavern-host/**", "tavern-gecko.yaml")
    }
    inputs.files(bundled).withPathSensitivity(PathSensitivity.RELATIVE)
    // Reuse Flutter's packaged fonts; only the immutable runtime bundle copies
    // them. Do not package a second set under tavern-host.
    val fonts = fileTree(rootProject.projectDir.parentFile.resolve("assets/fonts")) {
        include("Anthropic*-Roman.ttf", "Anthropic*-Italic.ttf", "NotoSansCJKsc-VF.ttf")
    }
    inputs.files(fonts).withPathSensitivity(PathSensitivity.RELATIVE)
    outputs.dir(tavernAssetManifest)
    doLast {
        val digest = MessageDigest.getInstance("SHA-256")
        val entries = (bundled.files.map {
            it.relativeTo(tavernAssetSource.asFile).invariantSeparatorsPath to it
        } + fonts.files.map { "flutter_assets/assets/fonts/${it.name}" to it }).sortedBy { it.first }
        val inventory = entries.joinToString("") { (path, file) ->
            val record = "${file.length()} $path\n"
            digest.update(record.toByteArray(Charsets.UTF_8))
            file.inputStream().use { input ->
                val buffer = ByteArray(8192)
                while (true) {
                    val count = input.read(buffer)
                    if (count < 0) break
                    digest.update(buffer, 0, count)
                }
            }
            record
        }
        val version = digest.digest().joinToString("") { "%02x".format(it) }
        val directory = tavernAssetManifest.get().asFile
        directory.mkdirs()
        directory.resolve("tavern-assets.manifest").writeText("$version\n$inventory")
    }
}
android.sourceSets.getByName("main").assets.srcDir(tavernAssetManifest.get().asFile)
tasks.named("preBuild").configure { dependsOn(prepareTavernAssetManifest) }
