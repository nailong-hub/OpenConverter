package com.openconverter.app.ui.theme

import android.app.Activity
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat

private val SpotifyDark = darkColorScheme(
    background       = OcBackground,
    surface          = OcSurface,
    surfaceVariant   = OcSurfaceVariant,
    primary          = OcPrimary,
    onPrimary        = OcOnPrimary,
    onBackground     = OcOnBackground,
    onSurface        = OcOnSurface,
    onSurfaceVariant = OcOnSurfaceVariant,
    error            = OcError,
    outline          = OcOutline,
    outlineVariant   = Color(0xFF2C2C2C),
)

private val SpotifyLight = lightColorScheme(
    background       = Color(0xFFF9F9F9),
    surface          = Color(0xFFFFFFFF),
    surfaceVariant   = Color(0xFFEEEEEE),
    primary          = Color(0xFF1DB954),
    onPrimary        = Color(0xFFFFFFFF),
    onBackground     = Color(0xFF121212),
    onSurface        = Color(0xFF121212),
    onSurfaceVariant = Color(0xFF5A5A5A),
    error            = Color(0xFFD32F2F),
    outline          = Color(0xFFCCCCCC),
    outlineVariant   = Color(0xFFE2E2E2),
)

@Composable
fun OpenConverterTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit
) {
    val colorScheme = if (darkTheme) SpotifyDark else SpotifyLight
    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? Activity)?.window ?: return@SideEffect
            @Suppress("DEPRECATION")
            window.statusBarColor = colorScheme.background.toArgb()
            @Suppress("DEPRECATION")
            window.navigationBarColor = colorScheme.background.toArgb()
            val controller = WindowCompat.getInsetsController(window, view)
            controller.isAppearanceLightStatusBars = !darkTheme
            controller.isAppearanceLightNavigationBars = !darkTheme
        }
    }
    MaterialTheme(
        colorScheme = colorScheme,
        typography  = OcTypography,
        content     = content,
    )
}
