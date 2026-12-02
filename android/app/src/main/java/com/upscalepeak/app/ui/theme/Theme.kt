package com.upscalepeak.app.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import com.upscalepeak.app.core.AppThemeMode

@Immutable
data class PeakPalette(
    val canvasBg: Color,
    val surfaceBg: Color,
    val cardBg: Color,
    val headerBg: Color,
    val border: Color,
    val borderStrong: Color,
    val accent: Color,
    val accentPressed: Color,
    val accentSoft: Color,
    val accentText: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val success: Color,
    val warning: Color,
    val danger: Color,
    val isDark: Boolean,
)

private val MidnightLavenderPalette = PeakPalette(
    canvasBg = Color(0xFF0C0A14),
    surfaceBg = Color(0xFF12101D),
    cardBg = Color(0xFF191627),
    headerBg = Color(0xFF0F0D18),
    border = Color(0xFF2A2440),
    borderStrong = Color(0xFF3D355C),
    accent = Color(0xFFC084FC),
    accentPressed = Color(0xFFA855F7),
    accentSoft = Color(0x28C084FC),
    accentText = Color(0xFF150D26),
    textPrimary = Color(0xFFF5F3FF),
    textSecondary = Color(0xFFB4AECB),
    success = Color(0xFF22C55E),
    warning = Color(0xFFF59E0B),
    danger = Color(0xFFEF4444),
    isDark = true,
)

private val CrispLightPalette = PeakPalette(
    canvasBg = Color(0xFFFAF8FF),
    surfaceBg = Color(0xFFFFFFFF),
    cardBg = Color(0xFFF3EFFB),
    headerBg = Color(0xFFFFFFFF),
    border = Color(0xFFE6DFF4),
    borderStrong = Color(0xFFCFC3E8),
    accent = Color(0xFF8B5CF6),
    accentPressed = Color(0xFF7C3AED),
    accentSoft = Color(0x26C084FC),
    accentText = Color(0xFFFFFFFF),
    textPrimary = Color(0xFF171126),
    textSecondary = Color(0xFF4F4666),
    success = Color(0xFF16A34A),
    warning = Color(0xFFD97706),
    danger = Color(0xFFDC2626),
    isDark = false,
)

val LocalPeakPalette = staticCompositionLocalOf { MidnightLavenderPalette }

@Composable
fun UpscalePeakTheme(
    themeMode: AppThemeMode,
    content: @Composable () -> Unit,
) {
    val palette = if (themeMode == AppThemeMode.DARK) MidnightLavenderPalette else CrispLightPalette
    val colorScheme = if (palette.isDark) {
        darkColorScheme(
            primary = palette.accent,
            onPrimary = palette.accentText,
            background = palette.canvasBg,
            onBackground = palette.textPrimary,
            surface = palette.surfaceBg,
            onSurface = palette.textPrimary,
            surfaceVariant = palette.cardBg,
            onSurfaceVariant = palette.textSecondary,
            outline = palette.borderStrong,
            error = palette.danger,
        )
    } else {
        lightColorScheme(
            primary = palette.accent,
            onPrimary = palette.accentText,
            background = palette.canvasBg,
            onBackground = palette.textPrimary,
            surface = palette.surfaceBg,
            onSurface = palette.textPrimary,
            surfaceVariant = palette.cardBg,
            onSurfaceVariant = palette.textSecondary,
            outline = palette.borderStrong,
            error = palette.danger,
        )
    }

    CompositionLocalProvider(LocalPeakPalette provides palette) {
        MaterialTheme(
            colorScheme = colorScheme,
            content = content,
        )
    }
}
