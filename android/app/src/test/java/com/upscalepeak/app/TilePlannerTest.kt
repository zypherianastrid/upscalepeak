package com.upscalepeak.app

import com.upscalepeak.app.core.TilePlanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TilePlannerTest {
    @Test
    fun chooseTileSizeAdaptsToAvailableRam() {
        assertEquals(128, TilePlanner.recommendedTileSize(availableRamMb = 900L, userOverride = 0))
        assertEquals(192, TilePlanner.recommendedTileSize(availableRamMb = 2400L, userOverride = 0))
        assertEquals(256, TilePlanner.recommendedTileSize(availableRamMb = 6000L, userOverride = 0))
        assertEquals(320, TilePlanner.recommendedTileSize(availableRamMb = 4000L, userOverride = 320))
        assertEquals(64, TilePlanner.recommendedTileSize(availableRamMb = 4000L, userOverride = 16))
    }

    @Test
    fun computePreviewSampleSizeKeepsPreviewWithinMaxEdge() {
        assertEquals(1, TilePlanner.computePreviewSampleSize(1024, 1024, maxEdge = 2048))
        assertEquals(2, TilePlanner.computePreviewSampleSize(4096, 4096, maxEdge = 2048))
        assertEquals(4, TilePlanner.computePreviewSampleSize(8192, 4096, maxEdge = 2048))
    }

    @Test
    fun buildTileGridCoversImageWithZeroMissingPixels() {
        val grid = TilePlanner.buildTileGrid(width = 500, height = 300, tileSize = 256)
        assertEquals(4, grid.size) // 2x2
        assertEquals(0, grid.first().x0)
        assertEquals(500, grid.last().x1)
        assertEquals(300, grid.last().y1)
        assertTrue(grid.all { it.x1 > it.x0 && it.y1 > it.y0 })
    }
}
