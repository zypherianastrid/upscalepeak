package com.upscalepeak.app.ui

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.upscalepeak.app.core.AiModelInfo
import com.upscalepeak.app.core.AppLanguage
import com.upscalepeak.app.core.AppThemeMode
import com.upscalepeak.app.core.ModelRegistry
import com.upscalepeak.app.core.NativeUpscaler
import com.upscalepeak.app.core.OutputImageFormat
import com.upscalepeak.app.data.CompletedUpscaleOutput
import com.upscalepeak.app.data.LoadedImageInfo
import com.upscalepeak.app.data.UpscaleForegroundService
import com.upscalepeak.app.data.UpscaleRepository
import com.upscalepeak.app.ui.components.ComparisonViewMode
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class StudioUiState(
    val language: AppLanguage = AppLanguage.EN,
    val themeMode: AppThemeMode = AppThemeMode.DARK,
    val viewMode: ComparisonViewMode = ComparisonViewMode.SLIDER,
    val models: List<AiModelInfo> = ModelRegistry.builtInModels,
    val selectedModel: AiModelInfo = ModelRegistry.builtInModels.last(), // RealSR General WDN v3 4x ready
    val loadedImage: LoadedImageInfo? = null,
    val completedOutput: CompletedUpscaleOutput? = null,
    val outputFormat: OutputImageFormat = OutputImageFormat.PNG,
    val compression: Int = 0,
    val tileSizeOverride: Int = 0,
    val doubleUpscale: Boolean = false,
    val ttaMode: Boolean = false,
    val useVulkan: Boolean = true,
    val hasVulkanGpu: Boolean = false,
    val gpuDeviceName: String = "Checking...",
    val isUpscaling: Boolean = false,
    val progressPercent: Float = 0f,
    val statusMessage: String? = null,
    val errorMessage: String? = null,
    val logs: List<String> = emptyList(),
)

class UpscaleViewModel(application: Application) : AndroidViewModel(application) {
    private val repository = UpscaleRepository(application)
    private val _uiState = MutableStateFlow(StudioUiState())
    val uiState: StateFlow<StudioUiState> = _uiState.asStateFlow()

    private var activeJob: Job? = null

    init {
        val hasVk = runCatching { NativeUpscaler.hasVulkanGpu() }.getOrDefault(false)
        val devName = runCatching { NativeUpscaler.getVulkanDeviceName() }.getOrDefault("CPU (OpenMP)")
        val customModels = repository.listCustomModels()
        _uiState.update {
            it.copy(
                hasVulkanGpu = hasVk,
                useVulkan = hasVk,
                gpuDeviceName = devName,
                models = ModelRegistry.builtInModels + customModels,
                logs = listOf("Initialized UpscalePeak Android ($devName, Vulkan=$hasVk)"),
            )
        }
    }

    fun selectImage(uri: Uri) {
        if (_uiState.value.isUpscaling) return
        _uiState.update {
            it.copy(
                errorMessage = null,
                statusMessage = if (it.language == AppLanguage.ID) "Memuat gambar..." else "Loading image...",
            )
        }
        viewModelScope.launch {
            repository.loadSelectedImage(uri)
                .onSuccess { info ->
                    _uiState.update {
                        it.copy(
                            loadedImage = info,
                            completedOutput = null,
                            errorMessage = null,
                            statusMessage = "${info.displayName} (${info.width}×${info.height})",
                            logs = it.logs + "Loaded ${info.displayName} (${info.width}x${info.height})",
                        )
                    }
                }
                .onFailure { err ->
                    _uiState.update {
                        it.copy(
                            errorMessage = err.message ?: "Failed to load image",
                            logs = it.logs + "Error loading image: ${err.message}",
                        )
                    }
                }
        }
    }

    fun importCustomModel(paramUri: Uri, binUri: Uri) {
        viewModelScope.launch {
            repository.importCustomModel(paramUri, binUri)
                .onSuccess { model ->
                    val customModels = repository.listCustomModels()
                    _uiState.update {
                        it.copy(
                            models = ModelRegistry.builtInModels + customModels,
                            selectedModel = model,
                            errorMessage = null,
                            statusMessage = "Imported model: ${model.id}",
                            logs = it.logs + "Imported custom model: ${model.id}",
                        )
                    }
                }
                .onFailure { err ->
                    _uiState.update {
                        it.copy(
                            errorMessage = err.message ?: "Custom model import failed",
                            logs = it.logs + "Custom model error: ${err.message}",
                        )
                    }
                }
        }
    }

    fun startUpscale() {
        val current = _uiState.value
        val img = current.loadedImage ?: return
        if (current.isUpscaling) return

        val appCtx = getApplication<Application>()
        runCatching { UpscaleForegroundService.start(appCtx, "Upscaling ${img.displayName}...") }

        activeJob = viewModelScope.launch {
            _uiState.update {
                it.copy(
                    isUpscaling = true,
                    progressPercent = 0f,
                    errorMessage = null,
                    statusMessage = null,
                    logs = it.logs + "Starting ${current.selectedModel.id} (Vulkan=${current.useVulkan})",
                )
            }
            var lastReportedInt = -1
            repository.runUpscale(
                imageInfo = img,
                model = current.selectedModel,
                doubleUpscale = current.doubleUpscale,
                tileSizeOverride = current.tileSizeOverride,
                useVulkan = current.useVulkan,
                ttaMode = current.ttaMode,
                outputFormat = current.outputFormat,
                compression = current.compression,
            ) { pct ->
                _uiState.update { it.copy(progressPercent = pct) }
                val pctInt = pct.toInt().coerceIn(0, 100)
                if (pctInt - lastReportedInt >= 5 || pctInt == 100) {
                    lastReportedInt = pctInt
                    runCatching {
                        UpscaleForegroundService.update(
                            appCtx,
                            "Upscaling ${img.displayName} ($pctInt%)",
                            pctInt,
                        )
                    }
                }
            }.onSuccess { out ->
                _uiState.update {
                    it.copy(
                        isUpscaling = false,
                        progressPercent = 100f,
                        completedOutput = out,
                        statusMessage = "Saved to Pictures/UpscalePeak/${out.outputFileName} (${out.outWidth}×${out.outHeight})",
                        logs = it.logs + "Completed ${out.outputFileName} (Vulkan=${out.usedVulkan})",
                    )
                }
            }.onFailure { err ->
                val isCancelled = err is InterruptedException
                _uiState.update {
                    it.copy(
                        isUpscaling = false,
                        progressPercent = 0f,
                        errorMessage = if (isCancelled) null else (err.message ?: "Upscale failed"),
                        statusMessage = if (isCancelled) "Cancelled" else it.statusMessage,
                        logs = it.logs + (if (isCancelled) "Job cancelled" else "Error: ${err.message}"),
                    )
                }
            }
            runCatching { UpscaleForegroundService.stop(appCtx) }
        }
    }

    fun cancelUpscale() {
        runCatching { NativeUpscaler.cancelActiveJob() }
        activeJob?.cancel()
    }

    fun resetWorkspace() {
        if (_uiState.value.isUpscaling) return
        _uiState.update {
            it.copy(loadedImage = null, completedOutput = null, errorMessage = null, statusMessage = null)
        }
    }

    fun setViewMode(mode: ComparisonViewMode) = _uiState.update { it.copy(viewMode = mode) }
    fun selectModel(model: AiModelInfo) = _uiState.update { it.copy(selectedModel = model) }
    fun setLanguage(lang: AppLanguage) = _uiState.update { it.copy(language = lang) }
    fun setThemeMode(theme: AppThemeMode) = _uiState.update { it.copy(themeMode = theme) }
    fun setOutputFormat(fmt: OutputImageFormat) = _uiState.update { it.copy(outputFormat = fmt) }
    fun setCompression(value: Int) = _uiState.update { it.copy(compression = value.coerceIn(0, 90)) }
    fun setTileSizeOverride(size: Int) = _uiState.update { it.copy(tileSizeOverride = size) }
    fun setDoubleUpscale(enabled: Boolean) = _uiState.update { it.copy(doubleUpscale = enabled) }
    fun setTtaMode(enabled: Boolean) = _uiState.update { it.copy(ttaMode = enabled) }
    fun setUseVulkan(enabled: Boolean) = _uiState.update { it.copy(useVulkan = enabled) }
    fun clearError() = _uiState.update { it.copy(errorMessage = null) }
}
