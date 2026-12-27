pluginManagement {
    repositories {
        // Optional offline mirror (e.g. a curl-fed local Maven repo
        // in sandboxes where Java cannot reach the network):
        //   gradle -PqumiLocalMaven=/path/to/repo ...
        providers.gradleProperty("qumiLocalMaven").orNull?.let {
            maven { url = uri(it) }
        }
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        providers.gradleProperty("qumiLocalMaven").orNull?.let {
            maven { url = uri(it) }
        }
        google()
        mavenCentral()
    }
}
rootProject.name = "QumiCompose"
include(":app")
