package org.openfiddles.qumi

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

// Material 3 theme (developer.android.com/develop/ui/compose/
// designsystems/material3 + m3.material.io):
//  - Material You dynamic color on Android 12+ (API 31+), seeded
//    from the user's wallpaper by Android.
//  - Fallback: Ember palette. Baby sky #8FD4F5 + softened ember
//    orange #F07840, with full Material 3 color roles for light and
//    dark.
//  - Sleep: purple/blue night scheme (stars drawn by the UI).
// Solid colors only; no liquid glass on the phone.

private val EmberOrange = Color(0xFFF07840)
private val BabySky = Color(0xFF8FD4F5)
private val DeepSky = Color(0xFF1F6FA8)

private val EmberLight = lightColorScheme(
    primary = EmberOrange,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFFFE0D0),
    onPrimaryContainer = Color(0xFF3A1600),
    secondary = DeepSky,
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFCFE9FA),
    onSecondaryContainer = Color(0xFF0A2E45),
    tertiary = Color(0xFF1FA37A),
    onTertiary = Color.White,
    tertiaryContainer = Color(0xFFC6F2E2),
    onTertiaryContainer = Color(0xFF052E21),
    background = Color(0xFFEAF5FC),
    onBackground = Color(0xFF141C24),
    surface = Color(0xFFF8FCFF),
    onSurface = Color(0xFF141C24),
    surfaceVariant = Color(0xFFDCE7F0),
    onSurfaceVariant = Color(0xFF3E4C59),
    surfaceContainer = Color(0xFFF0F7FC),
    surfaceContainerHigh = Color(0xFFE7F1F8),
    outline = Color(0xFF6B7C8C),
    outlineVariant = Color(0xFFB8C7D4),
    error = Color(0xFFBA1A1A),
    onError = Color.White,
    errorContainer = Color(0xFFFFDAD6),
    onErrorContainer = Color(0xFF410002),
)
private val EmberDark = darkColorScheme(
    primary = Color(0xFFFF9E66),
    onPrimary = Color(0xFF3A1600),
    primaryContainer = Color(0xFF7A3A14),
    onPrimaryContainer = Color(0xFFFFDBC8),
    secondary = BabySky,
    onSecondary = Color(0xFF00344F),
    secondaryContainer = Color(0xFF104C6B),
    onSecondaryContainer = Color(0xFFCBE7F8),
    tertiary = Color(0xFF6FD6B8),
    onTertiary = Color(0xFF003827),
    tertiaryContainer = Color(0xFF14523E),
    onTertiaryContainer = Color(0xFFB4F2DF),
    background = Color(0xFF10161D),
    onBackground = Color(0xFFE6EDF3),
    surface = Color(0xFF161E27),
    onSurface = Color(0xFFE6EDF3),
    surfaceVariant = Color(0xFF2A3541),
    onSurfaceVariant = Color(0xFFC0CCD8),
    surfaceContainer = Color(0xFF1C2530),
    surfaceContainerHigh = Color(0xFF232E3A),
    outline = Color(0xFF8B9BAB),
    outlineVariant = Color(0xFF3F4D5C),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
    errorContainer = Color(0xFF93000A),
    onErrorContainer = Color(0xFFFFDAD6),
)
private val SleepScheme = darkColorScheme(
    primary = Color(0xFF9D8CFF),
    onPrimary = Color(0xFF1B1040),
    primaryContainer = Color(0xFF3A2C7A),
    onPrimaryContainer = Color(0xFFE6E0FF),
    secondary = Color(0xFF7FD4F5),
    onSecondary = Color(0xFF00344F),
    secondaryContainer = Color(0xFF1B3A5C),
    onSecondaryContainer = Color(0xFFCDEBFF),
    tertiary = Color(0xFFB6A8FF),
    onTertiary = Color(0xFF261A5C),
    background = Color(0xFF120F2E),
    onBackground = Color(0xFFEDE9FF),
    surface = Color(0xFF1B1740),
    onSurface = Color(0xFFEDE9FF),
    surfaceVariant = Color(0xFF2E2860),
    onSurfaceVariant = Color(0xFFCFC6F0),
    surfaceContainer = Color(0xFF221D4C),
    surfaceContainerHigh = Color(0xFF292358),
    outline = Color(0xFF9A92C4),
    outlineVariant = Color(0xFF4A4378),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
)

private fun accentScheme(accent: String, dark: Boolean) = when (accent) {
    "sky" -> if (dark) EmberDark.copy(primary = BabySky, onPrimary = Color(0xFF00344F),
        primaryContainer = Color(0xFF104C6B), onPrimaryContainer = Color(0xFFCDEBFF))
    else EmberLight.copy(primary = DeepSky, onPrimary = Color.White,
        primaryContainer = Color(0xFFCFE9FA), onPrimaryContainer = Color(0xFF0A2E45))
    "grape" -> if (dark) EmberDark.copy(primary = Color(0xFFB39DFF), onPrimary = Color(0xFF261A5C),
        primaryContainer = Color(0xFF4A3A8C), onPrimaryContainer = Color(0xFFE6E0FF))
    else EmberLight.copy(primary = Color(0xFF7B5CD6), onPrimary = Color.White,
        primaryContainer = Color(0xFFE8DEFF), onPrimaryContainer = Color(0xFF25125A))
    "mint" -> if (dark) EmberDark.copy(primary = Color(0xFF5FD6B5), onPrimary = Color(0xFF003827),
        primaryContainer = Color(0xFF14523E), onPrimaryContainer = Color(0xFFB4F2DF))
    else EmberLight.copy(primary = Color(0xFF1FA37A), onPrimary = Color.White,
        primaryContainer = Color(0xFFC6F2E2), onPrimaryContainer = Color(0xFF052E21))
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
        shapes = Shapes(),
        content = content,
    )
}
