package com.upscalepeak.app.core

import android.content.res.AssetManager

fun interface UpscaleProgressListener {
    fun onProgress(percent: Float)
}

data class NativeUpscaleResult(
    val success: Boolean,
    val usedVulkan: Boolean,
    val cancelled: Boolean,
    val outWidth: Int,
    val outHeight: Int,
    val errorMessage: String?,
)

object NativeUpscaler {
    init {
        System.loadLibrary("upscalepeak_native")
    }

    external fun hasVulkanGpu(): Boolean

    external fun getVulkanDeviceName(): String

    external fun cancelActiveJob()

    external fun upscaleRgbaFile(
        assetManager: AssetManager,
        useAssetModel: Boolean,
        paramPath: String,
        binPath: String,
        inputRgbaPath: String,
        width: Int,
        height: Int,
        outputRgbaPath: String,
        modelScale: Int,
        tileSize: Int,
        tilePad: Int,
        useVulkan: Boolean,
        ttaMode: Boolean,
        listener: UpscaleProgressListener?,
    ): NativeUpscaleResult
}
