package com.upscalepeak.app.core

import java.nio.charset.StandardCharsets

object SecurityValidator {
    const val MAX_INPUT_EDGE_PX = 4096
    const val MAX_INPUT_PIXELS = 16_777_216L // 16 MP safe mobile upper bound
    const val MAX_INPUT_IMAGE_BYTES = 128L * 1024L * 1024L
    const val MAX_CUSTOM_MODEL_BYTES = 256L * 1024L * 1024L
    private const val NCNN_PARAM_MAGIC = "7767517"
    private val SAFE_MODEL_STEM_REGEX = Regex("^[A-Za-z0-9][A-Za-z0-9._-]{0,95}$")

    fun sanitizeModelStem(raw: String): String? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty() || ".." in trimmed || "/" in trimmed || "\\" in trimmed) {
            return null
        }
        return if (SAFE_MODEL_STEM_REGEX.matches(trimmed)) trimmed else null
    }

    fun isValidNcnnParamHeader(bytes: ByteArray): Boolean {
        if (bytes.size < NCNN_PARAM_MAGIC.length) return false
        val headLen = minOf(bytes.size, 64)
        val header = String(bytes, 0, headLen, StandardCharsets.US_ASCII)
        val firstLine = header.lineSequence().firstOrNull()?.trim() ?: return false
        return firstLine == NCNN_PARAM_MAGIC
    }

    fun validateImageDimensions(width: Int, height: Int): Result<Unit> {
        if (width <= 0 || height <= 0) {
            return Result.failure(IllegalArgumentException("Invalid image dimensions: ${width}x${height}"))
        }
        if (width > MAX_INPUT_EDGE_PX || height > MAX_INPUT_EDGE_PX) {
            return Result.failure(
                IllegalArgumentException(
                    "Image edge (${width}x${height}) exceeds safe mobile limit ($MAX_INPUT_EDGE_PX px)",
                ),
            )
        }
        val pixels = width.toLong() * height.toLong()
        if (pixels > MAX_INPUT_PIXELS) {
            return Result.failure(
                IllegalArgumentException(
                    "Image resolution ($pixels px) exceeds safe mobile limit ($MAX_INPUT_PIXELS px)",
                ),
            )
        }
        return Result.success(Unit)
    }

    fun validateCustomModelSize(sizeBytes: Long): Result<Unit> {
        if (sizeBytes <= 0L) {
            return Result.failure(IllegalArgumentException("Model file is empty"))
        }
        if (sizeBytes > MAX_CUSTOM_MODEL_BYTES) {
            return Result.failure(
                IllegalArgumentException("Model file exceeds 256 MB security limit"),
            )
        }
        return Result.success(Unit)
    }

    fun sanitizeOutputBaseName(raw: String): String {
        val base = raw.substringBeforeLast('.').trim()
        val cleaned = base.replace(Regex("[^A-Za-z0-9._-]"), "_").trim('_')
        return if (cleaned.isEmpty()) "upscalepeak_image" else cleaned.take(64)
    }
}
