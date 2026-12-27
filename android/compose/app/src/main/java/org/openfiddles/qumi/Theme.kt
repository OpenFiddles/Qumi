package org.openfiddles.qumi

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

// Official Material 3 theming (developer.android.com/develop/ui/
// compose/designsystems/material3 + m3.material.io):
//  - Material You dynamic color: dynamicLightColorScheme /
//    dynamicDarkColorScheme on Android 12+ (API 31+), seeded from
//    the user's wallpaper by the system.
//  - Fallback: Ember palette — baby sky blue + softened fiery
//    orange (OpenFiddles), light and dark.
//  - Sleep: purple/blue night scheme (stars drawn by the UI).
// Solid colors only; no liquid glass on phone.

private val EmberOrange = Color(0xFFF07840)
private val BabySky = Color(0xFF7FC8F8)
private val DeepSky = Color(0xFF2E9BE6)

private val EmberLight = lightColorScheme(
    primary = EmberOrange,
    onPrimary = Color.White,
    secondary = DeepSky,
    background = Color(0xFFDFF2FE),
    surface = Color.White,
    onBackground = Color(0xFF1D2B3A),
    onSurface = Color(0xFF1D2B3A),
)
private val EmberDark = darkColorScheme(
    primary = Color(0xFFFF9E66),
    onPrimary = Color(0xFF2A1400),
    secondary = BabySky,
    background = Color(0xFF141A22),
    surface = Color(0xFF1E2733),
    onBackground = Color(0xFFF2F6FA),
    onSurface = Color(0xFFF2F6FA),
)
private val SleepScheme = darkColorScheme(
    primary = Color(0xFF9D8CFF),
    onPrimary = Color(0xFF1B1040),
    secondary = Color(0xFF6EC3FF),
    background = Color(0xFF141033),
    surface = Color(0xFF241B4D),
    onBackground = Color(0xFFEDE9FF),
    onSurface = Color(0xFFEDE9FF),
)

private fun accentScheme(accent: String, dark: Boolean) = when (accent) {
    "sky" -> if (dark) EmberDark.copy(primary = BabySky) else EmberLight.copy(primary = DeepSky)
    "grape" -> if (dark) EmberDark.copy(primary = Color(0xFFB39DFF))
               else EmberLight.copy(primary = Color(0xFF7B5CD6), onPrimary = Color.White)
    "mint" -> if (dark) EmberDark.copy(primary = Color(0xFF5FD6B5))
              else EmberLight.copy(primary = Color(0xFF1FA37A), onPrimary = Color.White)
    else -> if (dark) EmberDark else EmberLight
}

/**
 * @param mode "system" | "light" | "dark"
 * @param accent "dynamic" (Material You) | "ember" | "sky" | "grape" | "mint"
 * @param sleeping she decided to sleep: purple/blue stars theme.
 */
@Composable
fun QumiTheme(
    mode: String,
    accent: String,
    sleeping: Boolean,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val dark = when (mode) {
        "dark" -> true
        "light" -> false
        else -> isSystemInDarkTheme()
    }
    val scheme = when {
        sleeping -> SleepScheme
        accent == "dynamic" && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S ->
            if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        else -> accentScheme(accent, dark)
    }
    MaterialTheme(
        colorScheme = scheme,
        typography = Typography(),
        content = content,
    )
}
