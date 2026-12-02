package com.upscalepeak.app.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.upscalepeak.app.core.AppThemeMode
import com.upscalepeak.app.ui.theme.UpscalePeakTheme

class MainActivity : ComponentActivity() {
    private val viewModel: UpscaleViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        setContent {
            val state by viewModel.uiState.collectAsState()

            LaunchedEffect(state.themeMode) {
                val style = if (state.themeMode == AppThemeMode.DARK) {
                    SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
                } else {
                    SystemBarStyle.light(
                        android.graphics.Color.TRANSPARENT,
                        android.graphics.Color.TRANSPARENT,
                    )
                }
                enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
            }

            val onImagePicked: (Uri?) -> Unit = { uri ->
                if (uri != null) {
                    runCatching {
                        contentResolver.takePersistableUriPermission(
                            uri,
                            Intent.FLAG_GRANT_READ_URI_PERMISSION,
                        )
                    }
                    viewModel.selectImage(uri)
                }
            }

            val photoPicker = rememberLauncherForActivityResult(
                contract = ActivityResultContracts.PickVisualMedia(),
                onResult = onImagePicked,
            )
            val fallbackImagePicker = rememberLauncherForActivityResult(
                contract = ActivityResultContracts.GetContent(),
                onResult = onImagePicked,
            )

            var pendingParamUri by remember { mutableStateOf<Uri?>(null) }
            val pickBinLauncher = rememberLauncherForActivityResult(
                contract = ActivityResultContracts.OpenDocument(),
            ) { binUri ->
                val paramUri = pendingParamUri
                pendingParamUri = null
                if (paramUri != null && binUri != null) {
                    viewModel.importCustomModel(paramUri, binUri)
                }
            }
            val pickParamLauncher = rememberLauncherForActivityResult(
                contract = ActivityResultContracts.OpenDocument(),
            ) { paramUri ->
                if (paramUri != null) {
                    pendingParamUri = paramUri
                    pickBinLauncher.launch(arrayOf("application/octet-stream", "*/*"))
                }
            }

            UpscalePeakTheme(themeMode = state.themeMode) {
                StudioScreen(
                    state = state,
                    onPickImage = {
                        try {
                            photoPicker.launch(
                                PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                            )
                        } catch (_: ActivityNotFoundException) {
                            fallbackImagePicker.launch("image/*")
                        }
                    },
                    onImportCustomModel = {
                        pickParamLauncher.launch(arrayOf("text/plain", "application/octet-stream", "*/*"))
                    },
                    onViewModeChange = viewModel::setViewMode,
                    onSelectModel = viewModel::selectModel,
                    onStartUpscale = viewModel::startUpscale,
                    onCancelUpscale = viewModel::cancelUpscale,
                    onResetWorkspace = viewModel::resetWorkspace,
                    onLanguageChange = viewModel::setLanguage,
                    onThemeChange = viewModel::setThemeMode,
                    onFormatChange = viewModel::setOutputFormat,
                    onCompressionChange = viewModel::setCompression,
                    onTileSizeChange = viewModel::setTileSizeOverride,
                    onDoubleUpscaleChange = viewModel::setDoubleUpscale,
                    onTtaChange = viewModel::setTtaMode,
                    onUseVulkanChange = viewModel::setUseVulkan,
                    onClearError = viewModel::clearError,
                )
            }
        }
    }
}
