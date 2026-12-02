package com.upscalepeak.app.ui.components

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.upscalepeak.app.ui.theme.LocalPeakPalette
import kotlin.math.roundToInt

enum class ComparisonViewMode {
    SLIDER,
    LENS,
}

@Composable
fun ComparisonCanvas(
    originalBitmap: Bitmap,
    upscaledBitmap: Bitmap?,
    viewMode: ComparisonViewMode,
    originalLabel: String,
    upscaledLabel: String,
    modifier: Modifier = Modifier,
) {
    val palette = LocalPeakPalette.current
    val origImage = remember(originalBitmap) { originalBitmap.asImageBitmap() }
    val upImage = remember(upscaledBitmap) { upscaledBitmap?.asImageBitmap() }

    var splitFraction by remember(originalBitmap, upscaledBitmap) { mutableFloatStateOf(0.5f) }
    var zoom by remember(originalBitmap, upscaledBitmap) { mutableFloatStateOf(1f) }
    var pan by remember(originalBitmap, upscaledBitmap) { mutableStateOf(Offset.Zero) }
    var lensTouch by remember { mutableStateOf<Offset?>(null) }

    BoxWithConstraints(
        modifier = modifier
            .fillMaxSize()
            .clip(RoundedCornerShape(18.dp))
            .background(palette.surfaceBg)
            .border(1.dp, palette.border, RoundedCornerShape(18.dp))
            .clipToBounds(),
    ) {
        val density = LocalDensity.current
        val containerMaxHeight = maxHeight
        val boxW = with(density) { maxWidth.toPx() }
        val boxH = with(density) { containerMaxHeight.toPx() }

        val interactionModifier = if (upImage != null && viewMode == ComparisonViewMode.LENS) {
            Modifier.pointerInput(upImage) {
                detectDragGestures(
                    onDragStart = { offset -> lensTouch = offset },
                    onDragEnd = { lensTouch = null },
                    onDragCancel = { lensTouch = null },
                    onDrag = { change, _ ->
                        change.consume()
                        lensTouch = change.position
                    },
                )
            }
        } else {
            Modifier
                .pointerInput(originalBitmap, upscaledBitmap) {
                    detectTapGestures(
                        onDoubleTap = {
                            zoom = if (zoom > 1.2f) 1f else 2.5f
                            pan = Offset.Zero
                        },
                    )
                }
                .pointerInput(originalBitmap, upscaledBitmap) {
                    detectTransformGestures { _, panChange, zoomChange, _ ->
                        val nextZoom = (zoom * zoomChange).coerceIn(1f, 8f)
                        val maxPanX = (boxW * (nextZoom - 1f)) * 0.5f
                        val maxPanY = (boxH * (nextZoom - 1f)) * 0.5f
                        zoom = nextZoom
                        pan = if (nextZoom <= 1.01f) {
                            Offset.Zero
                        } else {
                            Offset(
                                x = (pan.x + panChange.x).coerceIn(-maxPanX, maxPanX),
                                y = (pan.y + panChange.y).coerceIn(-maxPanY, maxPanY),
                            )
                        }
                    }
                }
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .then(interactionModifier),
        ) {
            Canvas(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer(
                        scaleX = zoom,
                        scaleY = zoom,
                        translationX = pan.x,
                        translationY = pan.y,
                    ),
            ) {
                val cw = size.width
                val ch = size.height
                val imgRatio = origImage.width.toFloat() / origImage.height.coerceAtLeast(1).toFloat()
                val boxRatio = cw / ch.coerceAtLeast(1f)
                val drawW: Float
                val drawH: Float
                if (imgRatio > boxRatio) {
                    drawW = cw
                    drawH = cw / imgRatio
                } else {
                    drawH = ch
                    drawW = ch * imgRatio
                }
                val left = ((cw - drawW) * 0.5f).roundToInt()
                val top = ((ch - drawH) * 0.5f).roundToInt()
                val dstSize = IntSize(drawW.roundToInt().coerceAtLeast(1), drawH.roundToInt().coerceAtLeast(1))
                val dstOffset = IntOffset(left, top)

                if (upImage == null) {
                    drawImage(
                        image = origImage,
                        dstOffset = dstOffset,
                        dstSize = dstSize,
                    )
                } else if (viewMode == ComparisonViewMode.LENS) {
                    drawImage(
                        image = upImage,
                        dstOffset = dstOffset,
                        dstSize = dstSize,
                    )
                } else {
                    val splitX = (cw * splitFraction).coerceIn(0f, cw)
                    clipRect(left = 0f, top = 0f, right = splitX, bottom = ch) {
                        drawImage(
                            image = origImage,
                            dstOffset = dstOffset,
                            dstSize = dstSize,
                        )
                    }
                    clipRect(left = splitX, top = 0f, right = cw, bottom = ch) {
                        drawImage(
                            image = upImage,
                            dstOffset = dstOffset,
                            dstSize = dstSize,
                        )
                    }
                }
            }

            if (upImage != null && viewMode == ComparisonViewMode.SLIDER) {
                val splitPx = (boxW * splitFraction).roundToInt()
                val handleWidthPx = with(density) { 36.dp.toPx() }
                Box(
                    modifier = Modifier
                        .offset { IntOffset((splitPx - handleWidthPx / 2f).roundToInt(), 0) }
                        .size(width = 36.dp, height = containerMaxHeight)
                        .pointerInput(boxW) {
                            detectDragGestures { change, dragAmount ->
                                change.consume()
                                splitFraction = (splitFraction + dragAmount.x / boxW.coerceAtLeast(1f))
                                    .coerceIn(0.05f, 0.95f)
                            }
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .size(width = 2.dp, height = containerMaxHeight)
                            .background(palette.accent),
                    )
                    Box(
                        modifier = Modifier
                            .size(30.dp)
                            .clip(CircleShape)
                            .background(palette.surfaceBg)
                            .border(2.dp, palette.accent, CircleShape),
                        contentAlignment = Alignment.Center,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(8.dp)
                                .clip(CircleShape)
                                .background(palette.accent),
                        )
                    }
                }

                // Corner badges
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(12.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.Top,
                ) {
                    PillBadge(text = originalLabel)
                    PillBadge(text = upscaledLabel)
                }
            }

            // 4x Dual-Pane Lens Loupe overlay when touching in LENS mode
            if (upImage != null && viewMode == ComparisonViewMode.LENS && lensTouch != null) {
                val touch = lensTouch!!
                val normX = (touch.x / boxW.coerceAtLeast(1f)).coerceIn(0f, 1f)
                val normY = (touch.y / boxH.coerceAtLeast(1f)).coerceIn(0f, 1f)

                Surface(
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .padding(top = 12.dp),
                    shape = RoundedCornerShape(14.dp),
                    color = palette.surfaceBg.copy(alpha = 0.95f),
                    tonalElevation = 6.dp,
                ) {
                    Row(
                        modifier = Modifier
                            .border(1.5.dp, palette.accent, RoundedCornerShape(14.dp))
                            .padding(6.dp),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        LensPane(
                            label = "$originalLabel 4x",
                            bitmap = origImage,
                            normX = normX,
                            normY = normY,
                        )
                        LensPane(
                            label = "$upscaledLabel 4x",
                            bitmap = upImage,
                            normX = normX,
                            normY = normY,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun LensPane(
    label: String,
    bitmap: androidx.compose.ui.graphics.ImageBitmap,
    normX: Float,
    normY: Float,
) {
    val palette = LocalPeakPalette.current
    Box(
        modifier = Modifier
            .size(124.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(Color.Black)
            .border(1.dp, palette.borderStrong, RoundedCornerShape(10.dp)),
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val cropW = (bitmap.width / 4).coerceAtLeast(16)
            val cropH = (bitmap.height / 4).coerceAtLeast(16)
            val cx = (normX * bitmap.width).roundToInt()
            val cy = (normY * bitmap.height).roundToInt()
            val sx = (cx - cropW / 2).coerceIn(0, (bitmap.width - cropW).coerceAtLeast(0))
            val sy = (cy - cropH / 2).coerceIn(0, (bitmap.height - cropH).coerceAtLeast(0))
            drawImage(
                image = bitmap,
                srcOffset = IntOffset(sx, sy),
                srcSize = IntSize(
                    cropW.coerceAtMost(bitmap.width - sx).coerceAtLeast(1),
                    cropH.coerceAtMost(bitmap.height - sy).coerceAtLeast(1),
                ),
                dstOffset = IntOffset.Zero,
                dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
            )
        }
        Surface(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .padding(4.dp),
            shape = RoundedCornerShape(8.dp),
            color = palette.surfaceBg.copy(alpha = 0.85f),
        ) {
            Text(
                text = label,
                color = palette.textPrimary,
                fontSize = 10.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
    }
}

@Composable
private fun PillBadge(text: String) {
    val palette = LocalPeakPalette.current
    Surface(
        shape = RoundedCornerShape(50),
        color = palette.surfaceBg.copy(alpha = 0.85f),
    ) {
        Text(
            text = text,
            color = palette.textPrimary,
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier
                .border(1.dp, palette.borderStrong, RoundedCornerShape(50))
                .padding(horizontal = 10.dp, vertical = 4.dp),
        )
    }
}
