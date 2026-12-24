plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

android {
    namespace = "io.github.qap1.yfph"
    compileSdk = 37
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    signingConfigs {
        System.getenv("YFPH_KEYSTORE")?.takeIf { it.isNotEmpty() }?.let { path ->
            create("own") {
                storeFile = file(path)
                storePassword = System.getenv("YFPH_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("YFPH_KEY_ALIAS")
                keyPassword = System.getenv("YFPH_KEY_PASSWORD")
            }
        }
    }

    defaultConfig {
        applicationId = "io.github.qap1.yfph"
        minSdk = 24
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    buildTypes {
        release {
            // yfph is given out as a file, not through a store. With YFPH_KEYSTORE set, the maker's own key
            // signs it, so that updates install over it. Without it, this machine's debug key does.
            signingConfig = signingConfigs.findByName("own") ?: signingConfigs.getByName("debug")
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
    // Reads printed and handwritten text on the phone itself.
    implementation("com.google.mlkit:text-recognition:16.0.1")
}
