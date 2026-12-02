package com.upscalepeak.app.core

data class TileRect(
    val x0: Int,
    val y0: Int,
    val x1: Int,
    val y1: Int,
)

object TilePlanner {
    const val DEFAULT_TILE_PAD = 10

    fun recommendedTileSize(availableRamMb: Long, userOverride: Int): Int {
        if (userOverride > 0) {
            return userOverride.coerceIn(64, 512)
        }
        return when {
            availableRamMb < 1500L -> 128
            availableRamMb < 3500L -> 192
            else -> 256
        }
    }

    fun computePreviewSampleSize(width: Int, height: Int, maxEdge: Int = 2048): Int {
        if (width <= 0 || height <= 0 || maxEdge <= 0) return 1
        var sample = 1
        while ((width / sample) > maxEdge || (height / sample) > maxEdge) {
            sample *= 2
        }
        return sample
    }

    fun buildTileGrid(width: Int, height: Int, tileSize: Int): List<TileRect> {
        val safeTile = tileSize.coerceAtLeast(32)
        val tiles = ArrayList<TileRect>()
        var y = 0
        while (y < height) {
            val y1 = minOf(y + safeTile, height)
            var x = 0
            while (x < width) {
                val x1 = minOf(x + safeTile, width)
                tiles.add(TileRect(x0 = x, y0 = y, x1 = x1, y1 = y1))
                x += safeTile
            }
            y += safeTile
        }
        return tiles
    }
}
