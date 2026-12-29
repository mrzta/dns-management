plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The same version as the Windows app: major and minor from its project file, then the number of the build on GitHub.
val base = Regex("<Version>(\\d+\\.\\d+)").find(rootDir.resolve("../app/DnsManagement.csproj").readText())!!.groupValues[1]
val build = providers.environmentVariable("GITHUB_RUN_NUMBER").orElse("0").get().toInt()

android {
    namespace = "tools.opsdesk.ns"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    buildToolsVersion = "37.0.0"

    defaultConfig {
        applicationId = "tools.opsdesk.ns"
        minSdk = 26
        targetSdk = 37
        versionName = "$base.$build"
        versionCode = build + 1
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        buildConfigField("boolean", "PRETEND_ACCOUNTS", "false")
        manifestPlaceholders["label"] = "OpsDesk NS"
    }

    // Without the key, a release can be built but not installed.
    signingConfigs {
        create("given") {
            providers.environmentVariable("OPSDESK_NS_KEYSTORE").orNull?.let {
                storeFile = file(it)
                storePassword = System.getenv("OPSDESK_NS_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("OPSDESK_NS_KEY_ALIAS")
                keyPassword = storePassword
            }
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName("given").takeIf { it.storeFile != null }
        }
        // What the tests use: built like a release, but it accepts pretend keys and installs next to the real app.
        create("trial") {
            initWith(getByName("release"))
            applicationIdSuffix = ".test"
            manifestPlaceholders["label"] = "OpsDesk NS Test"
            signingConfig = signingConfigs.getByName("debug")
            buildConfigField("boolean", "PRETEND_ACCOUNTS", "true")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    lint {
        // Library versions are raised on purpose, not because a newer one came out.
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
        warningsAsErrors = true
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
}
