package com.upscalepeak.app

import com.upscalepeak.app.data.ImageStreamHelper
import java.io.ByteArrayInputStream
import java.io.File
import java.nio.file.Files
import java.util.concurrent.atomic.AtomicInteger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ImageStreamLoaderTest {
    @Test
    fun oneShotStreamWithNullReturningBoundsProbeLoadsAndCachesFileOnce() {
        val tempDir = Files.createTempDirectory("upscalepeak_stream_ok").toFile()
        try {
            val destFile = File(tempDir, "active_input.img")
            val samplePayload = byteArrayOf(
                0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
                1, 2, 3, 4,
            )
            val openCount = AtomicInteger(0)

            val loaded = ImageStreamHelper.loadAndValidateFromOpener(
                openStream = {
                    // Simulate one-shot ContentProvider streams that can only be opened once.
                    if (openCount.incrementAndGet() == 1) {
                        ByteArrayInputStream(samplePayload)
                    } else {
                        null
                    }
                },
                destFile = destFile,
                maxBytes = 1024L,
                probeBounds = { cached ->
                    assertTrue(cached.isFile)
                    assertEquals(samplePayload.size.toLong(), cached.length())
                    1280 to 720
                },
                decodePreview = { cached, sampleSize ->
                    assertEquals(1, sampleSize)
                    "decoded:${cached.name}"
                },
            )

            assertEquals(1, openCount.get())
            assertEquals(1280, loaded.width)
            assertEquals(720, loaded.height)
            assertEquals("decoded:active_input.img", loaded.preview)
            assertTrue(loaded.cachedFile.isFile)
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun nullInputStreamThrowsUnableToOpenImageStream() {
        val tempDir = Files.createTempDirectory("upscalepeak_stream_null").toFile()
        try {
            val destFile = File(tempDir, "active_input.img")
            var thrown: Throwable? = null
            try {
                ImageStreamHelper.loadAndValidateFromOpener(
                    openStream = { null },
                    destFile = destFile,
                    probeBounds = { 100 to 100 },
                    decodePreview = { _, _ -> "ok" },
                )
            } catch (t: Throwable) {
                thrown = t
            }
            assertTrue(thrown is IllegalStateException)
            assertEquals("Unable to open image stream", thrown?.message)
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun oversizedStreamRejectsAndDoesNotPersistPartialFile() {
        val tempDir = Files.createTempDirectory("upscalepeak_stream_big").toFile()
        try {
            val destFile = File(tempDir, "active_input.img")
            val oversized = ByteArray(2048) { 0x42 }
            var thrown: Throwable? = null
            try {
                ImageStreamHelper.loadAndValidateFromOpener(
                    openStream = { ByteArrayInputStream(oversized) },
                    destFile = destFile,
                    maxBytes = 512L,
                    probeBounds = { 100 to 100 },
                    decodePreview = { _, _ -> "ok" },
                )
            } catch (t: Throwable) {
                thrown = t
            }
            assertTrue(thrown is IllegalArgumentException)
            assertFalse(destFile.exists())
        } finally {
            tempDir.deleteRecursively()
        }
    }
}
