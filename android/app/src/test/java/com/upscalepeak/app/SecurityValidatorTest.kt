package com.upscalepeak.app

import com.upscalepeak.app.core.SecurityValidator
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SecurityValidatorTest {
    @Test
    fun sanitizeModelStemRejectsTraversalAndIllegalChars() {
        assertEquals("my-model_4x.v2", SecurityValidator.sanitizeModelStem("my-model_4x.v2"))
        assertNull(SecurityValidator.sanitizeModelStem("../evil"))
        assertNull(SecurityValidator.sanitizeModelStem("dir/model"))
        assertNull(SecurityValidator.sanitizeModelStem("dir\\model"))
        assertNull(SecurityValidator.sanitizeModelStem("-flag"))
        assertNull(SecurityValidator.sanitizeModelStem(""))
    }

    @Test
    fun validateNcnnParamHeaderRequiresMagic7767517() {
        val valid = "7767517\n72 73\nInput input.1 0 1 data\n".toByteArray()
        val invalid = "not-a-param-file\n1 2\n".toByteArray()
        assertTrue(SecurityValidator.isValidNcnnParamHeader(valid))
        assertFalse(SecurityValidator.isValidNcnnParamHeader(invalid))
    }

    @Test
    fun validateInputDimensionsCapsDecompressionBombs() {
        assertTrue(SecurityValidator.validateImageDimensions(1920, 1080).isSuccess)
        assertTrue(SecurityValidator.validateImageDimensions(0, 100).isFailure)
        assertTrue(SecurityValidator.validateImageDimensions(8192, 4096).isFailure)
        assertTrue(SecurityValidator.validateImageDimensions(5000, 5000).isFailure)
    }

    @Test
    fun validateCustomModelSizeRejectsOversizedFiles() {
        assertTrue(SecurityValidator.validateCustomModelSize(2_435_272L).isSuccess)
        assertTrue(SecurityValidator.validateCustomModelSize(0L).isFailure)
        assertTrue(SecurityValidator.validateCustomModelSize(300L * 1024L * 1024L).isFailure)
    }
}
