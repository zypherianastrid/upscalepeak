package com.upscalepeak.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.upscalepeak.app.core.AppLanguage
import com.upscalepeak.app.core.AppThemeMode
import com.upscalepeak.app.core.OutputImageFormat
import com.upscalepeak.app.ui.theme.LocalPeakPalette
import kotlin.math.roundToInt

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsSheet(
    language: AppLanguage,
    themeMode: AppThemeMode,
    outputFormat: OutputImageFormat,
    compression: Int,
    tileSizeOverride: Int,
    doubleUpscale: Boolean,
    ttaMode: Boolean,
    useVulkan: Boolean,
    hasVulkanGpu: Boolean,
    gpuDeviceName: String,
    logs: List<String>,
    onLanguageChange: (AppLanguage) -> Unit,
    onThemeChange: (AppThemeMode) -> Unit,
    onFormatChange: (OutputImageFormat) -> Unit,
    onCompressionChange: (Int) -> Unit,
    onTileSizeChange: (Int) -> Unit,
    onDoubleUpscaleChange: (Boolean) -> Unit,
    onTtaChange: (Boolean) -> Unit,
    onUseVulkanChange: (Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalPeakPalette.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val isId = language == AppLanguage.ID

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = palette.surfaceBg,
        contentColor = palette.textPrimary,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(
                text = if (isId) "Pengaturan UpscalePeak" else "UpscalePeak Settings",
                fontSize = 18.sp,
                fontWeight = FontWeight.Bold,
                color = palette.textPrimary,
            )

            SettingsCard(title = if (isId) "FORMAT & KOMPRESI" else "OUTPUT FORMAT & COMPRESSION") {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutputImageFormat.entries.forEach { fmt ->
                        PeakChip(
                            label = fmt.name,
                            selected = outputFormat == fmt,
                            onClick = { onFormatChange(fmt) },
                        )
                    }
                }
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = if (isId) "Kompresi: $compression%" else "Compression: $compression%",
                    fontSize = 12.sp,
                    color = palette.textSecondary,
                )
                Slider(
                    value = compression.toFloat(),
                    onValueChange = { onCompressionChange(it.roundToInt()) },
                    valueRange = 0f..90f,
                    colors = SliderDefaults.colors(
                        thumbColor = palette.accent,
                        activeTrackColor = palette.accent,
                    ),
                )
            }

            SettingsCard(title = if (isId) "ENGINE AI & PERFORMA" else "AI ENGINE & PERFORMANCE") {
                Text(
                    text = "GPU: $gpuDeviceName",
                    fontSize = 12.sp,
                    color = palette.textSecondary,
                )
                ToggleRow(
                    title = if (isId) "Akselerasi GPU Vulkan" else "Vulkan GPU Acceleration",
                    subtitle = if (hasVulkanGpu) {
                        if (isId) "Aktifkan NCNN Vulkan GPU (fallback CPU otomatis)" else "Use NCNN Vulkan GPU (auto CPU fallback)"
                    } else {
                        if (isId) "Vulkan tidak terdeteksi, memakai CPU OpenMP" else "Vulkan unavailable, using CPU OpenMP"
                    },
                    checked = useVulkan && hasVulkanGpu,
                    enabled = hasVulkanGpu,
                    onCheckedChange = onUseVulkanChange,
                )
                ToggleRow(
                    title = "Double Upscale",
                    subtitle = if (isId) "Proses 2x beruntun (hingga 16x)" else "Run two passes consecutively (up to 16x)",
                    checked = doubleUpscale,
                    onCheckedChange = onDoubleUpscaleChange,
                )
                ToggleRow(
                    title = if (isId) "Mode TTA (Anti-Artefak)" else "TTA Mode (Anti-Artifact)",
                    subtitle = if (isId) "Meningkatkan ketajaman dengan waktu proses 2x" else "Flips & averages tiles for cleaner edges (2x slower)",
                    checked = ttaMode,
                    onCheckedChange = onTtaChange,
                )
                Spacer(modifier = Modifier.height(4.dp))
                Text(
                    text = if (isId) "Ukuran Tile Memori" else "Memory Tile Size",
                    fontSize = 12.sp,
                    color = palette.textSecondary,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(0 to "Auto", 128 to "128", 192 to "192", 256 to "256").forEach { (sz, lbl) ->
                        PeakChip(
                            label = lbl,
                            selected = tileSizeOverride == sz,
                            onClick = { onTileSizeChange(sz) },
                        )
                    }
                }
            }

            SettingsCard(title = if (isId) "TAMPILAN & BAHASA" else "APPEARANCE & LANGUAGE") {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PeakChip(
                        label = "Midnight Lavender",
                        selected = themeMode == AppThemeMode.DARK,
                        onClick = { onThemeChange(AppThemeMode.DARK) },
                    )
                    PeakChip(
                        label = "Crisp Light",
                        selected = themeMode == AppThemeMode.LIGHT,
                        onClick = { onThemeChange(AppThemeMode.LIGHT) },
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PeakChip(
                        label = "English",
                        selected = language == AppLanguage.EN,
                        onClick = { onLanguageChange(AppLanguage.EN) },
                    )
                    PeakChip(
                        label = "Bahasa Indonesia",
                        selected = language == AppLanguage.ID,
                        onClick = { onLanguageChange(AppLanguage.ID) },
                    )
                }
            }

            if (logs.isNotEmpty()) {
                SettingsCard(title = if (isId) "LOG DIAGNOSTIK" else "DIAGNOSTIC LOGS") {
                    logs.takeLast(8).forEach { line ->
                        Text(
                            text = line,
                            fontSize = 11.sp,
                            color = palette.textSecondary,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsCard(
    title: String,
    content: @Composable () -> Unit,
) {
    val palette = LocalPeakPalette.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(palette.cardBg)
            .border(1.dp, palette.border, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = title,
            fontSize = 11.sp,
            fontWeight = FontWeight.Bold,
            color = palette.accent,
        )
        content()
    }
}

@Composable
private fun ToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    enabled: Boolean = true,
    onCheckedChange: (Boolean) -> Unit,
) {
    val palette = LocalPeakPalette.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
            Text(text = title, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = palette.textPrimary)
            Text(text = subtitle, fontSize = 11.sp, color = palette.textSecondary)
        }
        Switch(checked = checked, onCheckedChange = onCheckedChange, enabled = enabled)
    }
}

@Composable
private fun PeakChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val palette = LocalPeakPalette.current
    FilterChip(
        selected = selected,
        onClick = onClick,
        label = { Text(label, fontSize = 12.sp) },
        colors = FilterChipDefaults.filterChipColors(
            selectedContainerColor = palette.accent,
            selectedLabelColor = palette.accentText,
        ),
    )
}
