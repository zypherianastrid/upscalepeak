package com.upscalepeak.app.ui

import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DarkMode
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.LightMode
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.upscalepeak.app.core.AppLanguage
import com.upscalepeak.app.core.AppThemeMode
import com.upscalepeak.app.ui.components.ComparisonCanvas
import com.upscalepeak.app.ui.components.ComparisonViewMode
import com.upscalepeak.app.ui.components.ModelPickerSheet
import com.upscalepeak.app.ui.components.SettingsSheet
import com.upscalepeak.app.ui.theme.LocalPeakPalette
import kotlin.math.roundToInt

@Composable
fun StudioScreen(
    state: StudioUiState,
    onPickImage: () -> Unit,
    onImportCustomModel: () -> Unit,
    onViewModeChange: (ComparisonViewMode) -> Unit,
    onSelectModel: (com.upscalepeak.app.core.AiModelInfo) -> Unit,
    onStartUpscale: () -> Unit,
    onCancelUpscale: () -> Unit,
    onResetWorkspace: () -> Unit,
    onLanguageChange: (AppLanguage) -> Unit,
    onThemeChange: (AppThemeMode) -> Unit,
    onFormatChange: (com.upscalepeak.app.core.OutputImageFormat) -> Unit,
    onCompressionChange: (Int) -> Unit,
    onTileSizeChange: (Int) -> Unit,
    onDoubleUpscaleChange: (Boolean) -> Unit,
    onTtaChange: (Boolean) -> Unit,
    onUseVulkanChange: (Boolean) -> Unit,
    onClearError: () -> Unit,
) {
    val palette = LocalPeakPalette.current
    val context = LocalContext.current
    val isId = state.language == AppLanguage.ID

    var showModelSheet by remember { mutableStateOf(false) }
    var showSettingsSheet by remember { mutableStateOf(false) }

    Scaffold(
        containerColor = palette.canvasBg,
        contentWindowInsets = WindowInsets.safeDrawing,
        topBar = {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.headerBg)
                    .statusBarsPadding()
                    .border(width = 1.dp, color = palette.border)
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(32.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(palette.accentSoft)
                            .border(1.dp, palette.accent, RoundedCornerShape(10.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.AutoAwesome,
                            contentDescription = null,
                            tint = palette.accent,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                    Column {
                        Text(
                            text = "UpscalePeak",
                            fontSize = 15.sp,
                            fontWeight = FontWeight.Bold,
                            color = palette.textPrimary,
                        )
                        Text(
                            text = "v1.1.0 • NCNN Vulkan",
                            fontSize = 11.sp,
                            color = palette.textSecondary,
                        )
                    }
                }

                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconButton(
                        onClick = {
                            onThemeChange(
                                if (state.themeMode == AppThemeMode.DARK) AppThemeMode.LIGHT else AppThemeMode.DARK,
                            )
                        },
                    ) {
                        Icon(
                            imageVector = if (state.themeMode == AppThemeMode.DARK) {
                                Icons.Rounded.LightMode
                            } else {
                                Icons.Rounded.DarkMode
                            },
                            contentDescription = "Toggle theme",
                            tint = palette.textPrimary,
                        )
                    }
                    IconButton(onClick = { showSettingsSheet = true }) {
                        Icon(
                            imageVector = Icons.Rounded.Settings,
                            contentDescription = "Settings",
                            tint = palette.textPrimary,
                        )
                    }
                }
            }
        },
    ) { innerPadding ->
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
        ) {
            val isWide = maxWidth >= 600.dp

            if (isWide) {
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(14.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    ControlsDock(
                        state = state,
                        isId = isId,
                        onPickImage = onPickImage,
                        onOpenModels = { showModelSheet = true },
                        onViewModeChange = onViewModeChange,
                        onStartUpscale = onStartUpscale,
                        onCancelUpscale = onCancelUpscale,
                        onResetWorkspace = onResetWorkspace,
                        onShareOutput = { shareUri ->
                            val intent = Intent(Intent.ACTION_SEND).apply {
                                type = state.outputFormat.mimeType
                                putExtra(Intent.EXTRA_STREAM, shareUri)
                                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                            }
                            context.startActivity(Intent.createChooser(intent, "Share Upscaled Image"))
                        },
                        modifier = Modifier
                            .width(310.dp)
                            .fillMaxHeight()
                            .verticalScroll(rememberScrollState()),
                    )

                    WorkspacePreviewPane(
                        state = state,
                        isId = isId,
                        onPickImage = onPickImage,
                        onClearError = onClearError,
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight(),
                    )
                }
            } else {
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .navigationBarsPadding()
                        .padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    WorkspacePreviewPane(
                        state = state,
                        isId = isId,
                        onPickImage = onPickImage,
                        onClearError = onClearError,
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth(),
                    )

                    ControlsDock(
                        state = state,
                        isId = isId,
                        onPickImage = onPickImage,
                        onOpenModels = { showModelSheet = true },
                        onViewModeChange = onViewModeChange,
                        onStartUpscale = onStartUpscale,
                        onCancelUpscale = onCancelUpscale,
                        onResetWorkspace = onResetWorkspace,
                        onShareOutput = { shareUri ->
                            val intent = Intent(Intent.ACTION_SEND).apply {
                                type = state.outputFormat.mimeType
                                putExtra(Intent.EXTRA_STREAM, shareUri)
                                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                            }
                            context.startActivity(Intent.createChooser(intent, "Share Upscaled Image"))
                        },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }

    if (showModelSheet) {
        ModelPickerSheet(
            models = state.models,
            selectedModelId = state.selectedModel.id,
            language = state.language,
            onSelectModel = onSelectModel,
            onImportCustomModel = onImportCustomModel,
            onDismiss = { showModelSheet = false },
        )
    }

    if (showSettingsSheet) {
        SettingsSheet(
            language = state.language,
            themeMode = state.themeMode,
            outputFormat = state.outputFormat,
            compression = state.compression,
            tileSizeOverride = state.tileSizeOverride,
            doubleUpscale = state.doubleUpscale,
            ttaMode = state.ttaMode,
            useVulkan = state.useVulkan,
            hasVulkanGpu = state.hasVulkanGpu,
            gpuDeviceName = state.gpuDeviceName,
            logs = state.logs,
            onLanguageChange = onLanguageChange,
            onThemeChange = onThemeChange,
            onFormatChange = onFormatChange,
            onCompressionChange = onCompressionChange,
            onTileSizeChange = onTileSizeChange,
            onDoubleUpscaleChange = onDoubleUpscaleChange,
            onTtaChange = onTtaChange,
            onUseVulkanChange = onUseVulkanChange,
            onDismiss = { showSettingsSheet = false },
        )
    }
}

@Composable
private fun WorkspacePreviewPane(
    state: StudioUiState,
    isId: Boolean,
    onPickImage: () -> Unit,
    onClearError: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalPeakPalette.current

    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (state.errorMessage != null) {
            Surface(
                shape = RoundedCornerShape(12.dp),
                color = palette.danger.copy(alpha = 0.16f),
                modifier = Modifier
                    .fillMaxWidth()
                    .border(1.dp, palette.danger, RoundedCornerShape(12.dp)),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = state.errorMessage,
                        color = palette.textPrimary,
                        fontSize = 12.sp,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(onClick = onClearError, modifier = Modifier.size(28.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = "Dismiss", tint = palette.textPrimary)
                    }
                }
            }
        }

        if (state.loadedImage == null) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(palette.surfaceBg)
                    .border(1.5.dp, palette.borderStrong, RoundedCornerShape(20.dp))
                    .clickable(enabled = !state.isUpscaling, onClick = onPickImage)
                    .padding(24.dp),
                contentAlignment = Alignment.Center,
            ) {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(56.dp)
                            .clip(RoundedCornerShape(16.dp))
                            .background(palette.accentSoft)
                            .border(1.dp, palette.accent, RoundedCornerShape(16.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Image,
                            contentDescription = null,
                            tint = palette.accent,
                            modifier = Modifier.size(28.dp),
                        )
                    }
                    Text(
                        text = if (isId) "Pilih Gambar" else "Select an Image",
                        fontSize = 17.sp,
                        fontWeight = FontWeight.Bold,
                        color = palette.textPrimary,
                    )
                    Text(
                        text = if (isId) {
                            "Ketuk untuk memilih PNG, JPG, atau WEBP dari galeri.\n100% diproses offline di perangkat."
                        } else {
                            "Tap to pick a PNG, JPG, or WEBP from your gallery.\n100% processed locally offline."
                        },
                        fontSize = 12.sp,
                        color = palette.textSecondary,
                    )
                }
            }
        } else {
            ComparisonCanvas(
                originalBitmap = state.loadedImage.previewBitmap,
                upscaledBitmap = state.completedOutput?.previewBitmap,
                viewMode = state.viewMode,
                originalLabel = if (isId) "Asli" else "Original",
                upscaledLabel = if (isId) "Hasil" else "Upscaled",
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            )
        }

        if (state.statusMessage != null) {
            Text(
                text = state.statusMessage,
                fontSize = 11.sp,
                color = palette.textSecondary,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun ControlsDock(
    state: StudioUiState,
    isId: Boolean,
    onPickImage: () -> Unit,
    onOpenModels: () -> Unit,
    onViewModeChange: (ComparisonViewMode) -> Unit,
    onStartUpscale: () -> Unit,
    onCancelUpscale: () -> Unit,
    onResetWorkspace: () -> Unit,
    onShareOutput: (android.net.Uri) -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalPeakPalette.current

    Column(
        modifier = modifier
            .clip(RoundedCornerShape(18.dp))
            .background(palette.cardBg)
            .border(1.dp, palette.border, RoundedCornerShape(18.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        // Model selector row
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(12.dp))
                .background(palette.surfaceBg)
                .border(1.dp, palette.borderStrong, RoundedCornerShape(12.dp))
                .clickable(enabled = !state.isUpscaling, onClick = onOpenModels)
                .padding(horizontal = 12.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                Text(
                    text = if (isId) "Model AI Aktif" else "Active AI Model",
                    fontSize = 11.sp,
                    color = palette.textSecondary,
                )
                Text(
                    text = state.selectedModel.displayName(state.language),
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = palette.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Icon(
                imageVector = Icons.Rounded.Tune,
                contentDescription = "Change model",
                tint = palette.accent,
            )
        }

        // View mode + output actions row when an image is loaded
        if (state.loadedImage != null) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                FilterChip(
                    selected = state.viewMode == ComparisonViewMode.SLIDER,
                    onClick = { onViewModeChange(ComparisonViewMode.SLIDER) },
                    label = { Text("Slider", fontSize = 12.sp) },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = palette.accent,
                        selectedLabelColor = palette.accentText,
                    ),
                )
                FilterChip(
                    selected = state.viewMode == ComparisonViewMode.LENS,
                    onClick = { onViewModeChange(ComparisonViewMode.LENS) },
                    label = { Text("4x Lens", fontSize = 12.sp) },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = palette.accent,
                        selectedLabelColor = palette.accentText,
                    ),
                )
                Spacer(modifier = Modifier.weight(1f))
                if (state.completedOutput?.shareUri != null) {
                    OutlinedButton(
                        onClick = { onShareOutput(state.completedOutput.shareUri) },
                        shape = RoundedCornerShape(10.dp),
                    ) {
                        Icon(Icons.Rounded.Share, contentDescription = "Share", modifier = Modifier.size(16.dp))
                    }
                }
                OutlinedButton(
                    onClick = onResetWorkspace,
                    enabled = !state.isUpscaling,
                    shape = RoundedCornerShape(10.dp),
                ) {
                    Text(if (isId) "Reset" else "Reset", fontSize = 12.sp)
                }
            }
        }

        if (state.isUpscaling) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                LinearProgressIndicator(
                    progress = { (state.progressPercent / 100f).coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(50)),
                    color = palette.accent,
                    trackColor = palette.surfaceBg,
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "${state.progressPercent.roundToInt()}%",
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.accent,
                    )
                    OutlinedButton(
                        onClick = onCancelUpscale,
                        shape = RoundedCornerShape(10.dp),
                    ) {
                        Text(if (isId) "Batal" else "Stop", color = palette.danger)
                    }
                }
            }
        } else {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                OutlinedButton(
                    onClick = onPickImage,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Text(if (isId) "Pilih Gambar" else "Pick Image")
                }

                Button(
                    onClick = onStartUpscale,
                    enabled = state.loadedImage != null,
                    shape = RoundedCornerShape(12.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.accent,
                        contentColor = palette.accentText,
                    ),
                    modifier = Modifier.weight(1.3f),
                ) {
                    Text(
                        text = if (isId) "UpscalePeak" else "UpscalePeak",
                        fontWeight = FontWeight.Bold,
                    )
                }
            }
        }
    }
}
