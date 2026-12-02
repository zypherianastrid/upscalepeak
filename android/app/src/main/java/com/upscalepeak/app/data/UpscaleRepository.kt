package com.upscalepeak.app.data

import android.app.ActivityManager
import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import com.upscalepeak.app.core.AiModelInfo
import com.upscalepeak.app.core.ModelRegistry
import com.upscalepeak.app.core.NativeUpscaleResult
import com.upscalepeak.app.core.NativeUpscaler
import com.upscalepeak.app.core.OutputImageFormat
import com.upscalepeak.app.core.SecurityValidator
import com.upscalepeak.app.core.TilePlanner
import java.io.File
import java.io.FileOutputStream
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

data class LoadedImageInfo(
    val uri: Uri,
    val displayName: String,
    val width: Int,
    val height: Int,
    val previewBitmap: Bitmap,
)

data class CompletedUpscaleOutput(
    val previewBitmap: Bitmap,
    val outWidth: Int,
    val outHeight: Int,
    val usedVulkan: Boolean,
    val savedGalleryUri: Uri?,
    val shareUri: Uri?,
    val outputFileName: String,
)

class UpscaleRepository(private val context: Context) {
    private val customModelsDir: File = File(context.filesDir, "custom_models").apply { mkdirs() }
    private val scratchDir: File = File(context.cacheDir, "work").apply { mkdirs() }
    private val shareDir: File = File(context.cacheDir, "shared").apply { mkdirs() }

    fun availableMemoryMb(): Long {
        val am = context.getSystemService(ActivityManager::class.java)
        val info = ActivityManager.MemoryInfo()
        am.getMemoryInfo(info)
        return info.availMem / (1024L * 1024L)
    }

    fun listCustomModels(): List<AiModelInfo> {
        val params = customModelsDir.listFiles { f -> f.isFile && f.extension.equals("param", ignoreCase = true) }
            .orEmpty()
        val out = ArrayList<AiModelInfo>()
        for (p in params) {
            val stem = SecurityValidator.sanitizeModelStem(p.nameWithoutExtension) ?: continue
            val bin = File(customModelsDir, "$stem.bin")
            if (bin.isFile) {
                out.add(ModelRegistry.customModelInfo(stem))
            }
        }
        return out.sortedBy { it.id }
    }

    suspend fun importCustomModel(paramUri: Uri, binUri: Uri): Result<AiModelInfo> =
        withContext(Dispatchers.IO) {
            runCatching {
                val rawName = resolveDisplayName(paramUri).substringBeforeLast('.')
                val stem = SecurityValidator.sanitizeModelStem(rawName)
                    ?: throw IllegalArgumentException("Unsafe custom model filename: $rawName")

                val paramBytes = context.contentResolver.openInputStream(paramUri)?.use { it.readBytes() }
                    ?: throw IllegalStateException("Cannot read .param file")
                SecurityValidator.validateCustomModelSize(paramBytes.size.toLong()).getOrThrow()
                if (!SecurityValidator.isValidNcnnParamHeader(paramBytes)) {
                    throw IllegalArgumentException("Invalid NCNN .param header (expected magic 7767517)")
                }

                val binSize = queryFileSize(binUri)
                if (binSize > 0L) {
                    SecurityValidator.validateCustomModelSize(binSize).getOrThrow()
                }

                val targetParam = File(customModelsDir, "$stem.param")
                val targetBin = File(customModelsDir, "$stem.bin")
                targetParam.writeBytes(paramBytes)
                var copiedBytes = 0L
                context.contentResolver.openInputStream(binUri)?.use { input ->
                    FileOutputStream(targetBin).use { output ->
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            val n = input.read(buf)
                            if (n <= 0) break
                            copiedBytes += n
                            if (copiedBytes > SecurityValidator.MAX_CUSTOM_MODEL_BYTES) {
                                targetParam.delete()
                                targetBin.delete()
                                throw IllegalArgumentException("Model .bin exceeds 256 MB limit")
                            }
                            output.write(buf, 0, n)
                        }
                    }
                } ?: throw IllegalStateException("Cannot read .bin file")

                SecurityValidator.validateCustomModelSize(copiedBytes).getOrThrow()
                ModelRegistry.customModelInfo(stem)
            }
        }

    suspend fun loadSelectedImage(uri: Uri): Result<LoadedImageInfo> =
        withContext(Dispatchers.IO) {
            runCatching {
                val boundsOpts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                context.contentResolver.openInputStream(uri)?.use {
                    BitmapFactory.decodeStream(it, null, boundsOpts)
                } ?: throw IllegalStateException("Unable to open image stream")

                val width = boundsOpts.outWidth
                val height = boundsOpts.outHeight
                SecurityValidator.validateImageDimensions(width, height).getOrThrow()

                val sampleSize = TilePlanner.computePreviewSampleSize(width, height, maxEdge = 2048)
                val decodeOpts = BitmapFactory.Options().apply {
                    inSampleSize = sampleSize
                    inPreferredConfig = Bitmap.Config.ARGB_8888
                }
                val preview = context.contentResolver.openInputStream(uri)?.use {
                    BitmapFactory.decodeStream(it, null, decodeOpts)
                } ?: throw IllegalStateException("Corrupt or unsupported image file")

                LoadedImageInfo(
                    uri = uri,
                    displayName = resolveDisplayName(uri),
                    width = width,
                    height = height,
                    previewBitmap = preview,
                )
            }
        }

    suspend fun runUpscale(
        imageInfo: LoadedImageInfo,
        model: AiModelInfo,
        doubleUpscale: Boolean,
        tileSizeOverride: Int,
        useVulkan: Boolean,
        ttaMode: Boolean,
        outputFormat: OutputImageFormat,
        compression: Int,
        onProgress: (Float) -> Unit,
    ): Result<CompletedUpscaleOutput> = withContext(Dispatchers.IO) {
        runCatching {
            val fullInput = decodeFullRgbaBitmap(imageInfo.uri)
            val pass1InFile = File(scratchDir, "pass1_in.rgba")
            val pass1OutFile = File(scratchDir, "pass1_out.rgba")
            val pass2OutFile = File(scratchDir, "pass2_out.rgba")
            pass1InFile.delete()
            pass1OutFile.delete()
            pass2OutFile.delete()

            val inW = fullInput.width
            val inH = fullInput.height
            writeBitmapRgba(fullInput, pass1InFile)
            fullInput.recycle()

            val tileSize = TilePlanner.recommendedTileSize(availableMemoryMb(), tileSizeOverride)
            val (paramPath, binPath) = if (model.isBuiltIn) {
                "models/${model.id}.param" to "models/${model.id}.bin"
            } else {
                File(customModelsDir, "${model.id}.param").absolutePath to
                    File(customModelsDir, "${model.id}.bin").absolutePath
            }

            val res1 = NativeUpscaler.upscaleRgbaFile(
                assetManager = context.assets,
                useAssetModel = model.isBuiltIn,
                paramPath = paramPath,
                binPath = binPath,
                inputRgbaPath = pass1InFile.absolutePath,
                width = inW,
                height = inH,
                outputRgbaPath = pass1OutFile.absolutePath,
                modelScale = model.scale,
                tileSize = tileSize,
                tilePad = TilePlanner.DEFAULT_TILE_PAD,
                useVulkan = useVulkan,
                ttaMode = ttaMode,
            ) { pct ->
                onProgress(if (doubleUpscale) pct * 0.5f else pct)
            }
            pass1InFile.delete()

            val finalRgbaFile: File
            val finalRes: NativeUpscaleResult
            if (res1.success && doubleUpscale) {
                val res2 = NativeUpscaler.upscaleRgbaFile(
                    assetManager = context.assets,
                    useAssetModel = model.isBuiltIn,
                    paramPath = paramPath,
                    binPath = binPath,
                    inputRgbaPath = pass1OutFile.absolutePath,
                    width = res1.outWidth,
                    height = res1.outHeight,
                    outputRgbaPath = pass2OutFile.absolutePath,
                    modelScale = model.scale,
                    tileSize = tileSize,
                    tilePad = TilePlanner.DEFAULT_TILE_PAD,
                    useVulkan = res1.usedVulkan,
                    ttaMode = ttaMode,
                ) { pct ->
                    onProgress(50f + pct * 0.5f)
                }
                pass1OutFile.delete()
                finalRgbaFile = pass2OutFile
                finalRes = res2
            } else {
                finalRgbaFile = pass1OutFile
                finalRes = res1
            }

            if (finalRes.cancelled) {
                finalRgbaFile.delete()
                throw InterruptedException("Upscaling cancelled")
            }
            if (!finalRes.success) {
                finalRgbaFile.delete()
                throw IllegalStateException(finalRes.errorMessage ?: "Native upscaling failed")
            }

            val effectiveScale = if (doubleUpscale) model.scale * model.scale else model.scale
            val safeBase = SecurityValidator.sanitizeOutputBaseName(imageInfo.displayName)
            val outputName = "${safeBase}_upscalepeak_${effectiveScale}x_${model.id}.${outputFormat.ext}"

            val previewBitmap = readSubsampledRgbaPreview(
                rgbaFile = finalRgbaFile,
                width = finalRes.outWidth,
                height = finalRes.outHeight,
                maxEdge = 2048,
            )
            val fullBitmap = readFullRgbaBitmap(finalRgbaFile, finalRes.outWidth, finalRes.outHeight)
            finalRgbaFile.delete()

            val shareFile = File(shareDir, outputName)
            shareDir.listFiles()?.forEach { if (it.name != outputName) it.delete() }
            writeCompressedBitmap(fullBitmap, shareFile, outputFormat, compression)
            val shareUri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                shareFile,
            )
            val galleryUri = saveToMediaStore(fullBitmap, outputName, outputFormat, compression)
            fullBitmap.recycle()

            CompletedUpscaleOutput(
                previewBitmap = previewBitmap,
                outWidth = finalRes.outWidth,
                outHeight = finalRes.outHeight,
                usedVulkan = finalRes.usedVulkan,
                savedGalleryUri = galleryUri,
                shareUri = shareUri,
                outputFileName = outputName,
            )
        }
    }

    private fun decodeFullRgbaBitmap(uri: Uri): Bitmap {
        val opts = BitmapFactory.Options().apply {
            inPreferredConfig = Bitmap.Config.ARGB_8888
            inMutable = false
        }
        return context.contentResolver.openInputStream(uri)?.use {
            BitmapFactory.decodeStream(it, null, opts)
        } ?: throw IllegalStateException("Failed to decode full input bitmap")
    }

    private fun writeBitmapRgba(bitmap: Bitmap, dest: File) {
        val rgba = if (bitmap.config == Bitmap.Config.ARGB_8888) {
            bitmap
        } else {
            bitmap.copy(Bitmap.Config.ARGB_8888, false)
        }
        val buf = ByteBuffer.allocate(rgba.byteCount)
        rgba.copyPixelsToBuffer(buf)
        FileOutputStream(dest).use { it.write(buf.array()) }
        if (rgba !== bitmap) rgba.recycle()
    }

    private fun readFullRgbaBitmap(rgbaFile: File, width: Int, height: Int): Bitmap {
        val bytes = rgbaFile.readBytes()
        val bmp = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        bmp.copyPixelsFromBuffer(ByteBuffer.wrap(bytes))
        return bmp
    }

    private fun readSubsampledRgbaPreview(
        rgbaFile: File,
        width: Int,
        height: Int,
        maxEdge: Int,
    ): Bitmap {
        val sample = TilePlanner.computePreviewSampleSize(width, height, maxEdge)
        val outW = maxOf(1, width / sample)
        val outH = maxOf(1, height / sample)
        val outBytes = ByteArray(outW * outH * 4)
        val rowBytes = ByteArray(width * 4)
        rgbaFile.inputStream().use { input ->
            var dstRow = 0
            for (y in 0 until height) {
                var read = 0
                while (read < rowBytes.size) {
                    val n = input.read(rowBytes, read, rowBytes.size - read)
                    if (n <= 0) break
                    read += n
                }
                if (y % sample == 0 && dstRow < outH) {
                    val dstOffset = dstRow * outW * 4
                    for (x in 0 until outW) {
                        val sx = minOf(width - 1, x * sample) * 4
                        val dx = dstOffset + x * 4
                        outBytes[dx] = rowBytes[sx]
                        outBytes[dx + 1] = rowBytes[sx + 1]
                        outBytes[dx + 2] = rowBytes[sx + 2]
                        outBytes[dx + 3] = rowBytes[sx + 3]
                    }
                    dstRow++
                }
            }
        }
        val bmp = Bitmap.createBitmap(outW, outH, Bitmap.Config.ARGB_8888)
        bmp.copyPixelsFromBuffer(ByteBuffer.wrap(outBytes))
        return bmp
    }

    private fun writeCompressedBitmap(
        bitmap: Bitmap,
        dest: File,
        format: OutputImageFormat,
        compression: Int,
    ) {
        val quality = (100 - compression).coerceIn(10, 100)
        val compressFmt = compressFormatFor(format)
        FileOutputStream(dest).use { out ->
            bitmap.compress(compressFmt, quality, out)
        }
    }

    private fun saveToMediaStore(
        bitmap: Bitmap,
        fileName: String,
        format: OutputImageFormat,
        compression: Int,
    ): Uri? {
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, fileName)
            put(MediaStore.Images.Media.MIME_TYPE, format.mimeType)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/UpscalePeak")
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
        }
        val resolver = context.contentResolver
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: return null
        val quality = (100 - compression).coerceIn(10, 100)
        try {
            resolver.openOutputStream(uri)?.use { out ->
                bitmap.compress(compressFormatFor(format), quality, out)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                values.clear()
                values.put(MediaStore.Images.Media.IS_PENDING, 0)
                resolver.update(uri, values, null, null)
            }
            return uri
        } catch (t: Throwable) {
            resolver.delete(uri, null, null)
            throw t
        }
    }

    private fun compressFormatFor(format: OutputImageFormat): Bitmap.CompressFormat = when (format) {
        OutputImageFormat.PNG -> Bitmap.CompressFormat.PNG
        OutputImageFormat.JPG -> Bitmap.CompressFormat.JPEG
        OutputImageFormat.WEBP -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Bitmap.CompressFormat.WEBP_LOSSY
        } else {
            @Suppress("DEPRECATION")
            Bitmap.CompressFormat.WEBP
        }
    }

    private fun resolveDisplayName(uri: Uri): String {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0) {
                        val name = cursor.getString(idx)
                        if (!name.isNullOrBlank()) return name
                    }
                }
            }
        return uri.lastPathSegment?.substringAfterLast('/') ?: "image.png"
    }

    private fun queryFileSize(uri: Uri): Long {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)
            ?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex(OpenableColumns.SIZE)
                    if (idx >= 0) return cursor.getLong(idx)
                }
            }
        return -1L
    }
}
