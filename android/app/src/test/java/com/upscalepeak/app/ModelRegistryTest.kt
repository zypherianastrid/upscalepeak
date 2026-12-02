package com.upscalepeak.app

import com.upscalepeak.app.core.AppLanguage
import com.upscalepeak.app.core.ModelRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ModelRegistryTest {
    @Test
    fun builtInModelsIncludeSixModelsAndRealSrWdn() {
        val models = ModelRegistry.builtInModels
        assertEquals(6, models.size)
        val wdn = models.firstOrNull { it.id == "realesr-general-wdn-v3-4x" }
        assertTrue("Expected realesr-general-wdn-v3-4x in built-in models", wdn != null)
        assertEquals(4, wdn!!.scale)
        assertEquals("RealSR General WDN v3 4x", wdn.displayName(AppLanguage.EN))
        assertTrue(wdn.description(AppLanguage.ID).contains("Wavelet Denoise"))
    }

    @Test
    fun inferScaleHandles2x3xAndDefault4x() {
        assertEquals(2, ModelRegistry.inferScale("realesrgan-x2plus"))
        assertEquals(2, ModelRegistry.inferScale("Anime_2X_Fast"))
        assertEquals(3, ModelRegistry.inferScale("custom-x3-model"))
        assertEquals(4, ModelRegistry.inferScale("realesr-general-wdn-v3-4x"))
        assertEquals(4, ModelRegistry.inferScale("unknown-model"))
    }
}
