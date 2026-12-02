package com.upscalepeak.app.core

enum class AppLanguage {
    EN,
    ID,
}

enum class AppThemeMode {
    DARK,
    LIGHT,
}

enum class OutputImageFormat(val ext: String, val mimeType: String) {
    PNG("png", "image/png"),
    JPG("jpg", "image/jpeg"),
    WEBP("webp", "image/webp"),
}

data class AiModelInfo(
    val id: String,
    val scale: Int,
    val isBuiltIn: Boolean,
    private val nameEn: String,
    private val nameId: String,
    private val descEn: String,
    private val descId: String,
) {
    fun displayName(language: AppLanguage): String = when (language) {
        AppLanguage.EN -> nameEn
        AppLanguage.ID -> nameId
    }

    fun description(language: AppLanguage): String = when (language) {
        AppLanguage.EN -> descEn
        AppLanguage.ID -> descId
    }
}

object ModelRegistry {
    val builtInModels: List<AiModelInfo> = listOf(
        AiModelInfo(
            id = "animesharp-4x",
            scale = 4,
            isBuiltIn = true,
            nameEn = "AnimeSharp",
            nameId = "AnimeSharp",
            descEn = "High-precision 4x model (Kim2091 AnimeSharp) for crisp anime, line art, and illustrations.",
            descId = "Model 4x presisi tinggi (Kim2091 AnimeSharp) untuk anime, line art, dan ilustrasi tajam.",
        ),
        AiModelInfo(
            id = "ultramix-balanced-4x",
            scale = 4,
            isBuiltIn = true,
            nameEn = "Ultramix (Non-Commercial)",
            nameId = "Ultramix (Non-Komersial)",
            descEn = "For natural images with a balance of sharpness and detail.",
            descId = "Untuk gambar natural dengan keseimbangan ketajaman dan detail.",
        ),
        AiModelInfo(
            id = "esrgan-animesharp-4x",
            scale = 4,
            isBuiltIn = true,
            nameEn = "ESRGAN AnimeSharp 4x",
            nameId = "ESRGAN AnimeSharp 4x",
            descEn = "Sharp 4x upscaling tailored for anime, illustrations, and crisp line art.",
            descId = "Upscaling 4x tajam khusus untuk anime, ilustrasi, dan garis bersih.",
        ),
        AiModelInfo(
            id = "esrgan-ultramix-balanced-4x",
            scale = 4,
            isBuiltIn = true,
            nameEn = "ESRGAN UltraMix Balanced 4x",
            nameId = "ESRGAN UltraMix Balanced 4x",
            descEn = "Balanced 4x ESRGAN model preserving natural textures with clean details.",
            descId = "Model ESRGAN 4x seimbang yang menjaga tekstur alami dengan detail bersih.",
        ),
        AiModelInfo(
            id = "realesr-general-v3-4x",
            scale = 4,
            isBuiltIn = true,
            nameEn = "RealESR General v3 4x",
            nameId = "RealESR General v3 4x",
            descEn = "Fast, lightweight 4x general-purpose upscaler for everyday photos and graphics.",
            descId = "Upscaler 4x cepat dan ringan untuk foto dan grafis sehari-hari.",
        ),
        AiModelInfo(
            id = "realesr-general-wdn-v3-4x",
            scale = 4,
            isBuiltIn = true,
            nameEn = "RealSR General WDN v3 4x",
            nameId = "RealSR General WDN v3 4x",
            descEn = "4x general-purpose upscaler with built-in Wavelet Denoise (WDN) for noisy or compressed photos.",
            descId = "Upscaler serbaguna 4x dengan Wavelet Denoise (WDN) bawaan untuk foto berbintik atau terkompresi.",
        ),
    )

    fun inferScale(modelId: String): Int {
        val lower = modelId.lowercase()
        return when {
            "x2" in lower || "2x" in lower -> 2
            "x3" in lower || "3x" in lower -> 3
            else -> 4
        }
    }

    fun customModelInfo(stem: String): AiModelInfo {
        val scale = inferScale(stem)
        return AiModelInfo(
            id = stem,
            scale = scale,
            isBuiltIn = false,
            nameEn = stem,
            nameId = stem,
            descEn = "Custom NCNN model ($scale" + "x) imported into private app storage.",
            descId = "Model NCNN kustom ($scale" + "x) dari penyimpanan privat aplikasi.",
        )
    }
}
