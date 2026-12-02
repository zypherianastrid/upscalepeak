//! English and Indonesian localization dictionaries with compile-time parity checks.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Supported UI display languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Id,
}

/// Summary report comparing translation key sets across English and Indonesian.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct I18nParityReport {
    pub en_count: usize,
    pub id_count: usize,
    pub missing_in_id: Vec<String>,
    pub missing_in_en: Vec<String>,
    pub parity: bool,
}

const EN_ENTRIES: &[(&str, &str)] = &[
    ("TITLE", "UpscalePeak"),
    ("HEADER.DESCRIPTION", "AI Image Upscaler"),
    ("SETTINGS.TITLE", "Settings"),
    ("SETTINGS.CHANGE_LANGUAGE.TITLE", "Change Language"),
    ("SETTINGS.IMAGE_COMPRESSION.TITLE", "Image Compression"),
    (
        "SETTINGS.IMAGE_COMPRESSION.DESCRIPTION",
        "PNG compression is lossless, so it might not reduce the file size significantly and higher compression values might affect the performance. JPG and WebP compression is lossy.",
    ),
    ("SETTINGS.CUSTOM_MODELS.TITLE", "ADD CUSTOM MODELS"),
    ("SETTINGS.CUSTOM_MODELS.BUTTON_FOLDER", "Select Folder"),
    (
        "SETTINGS.CUSTOM_MODELS.DESCRIPTION",
        "You can add your own NCNN (.param + .bin) or ONNX (.onnx) models easily.",
    ),
    ("SETTINGS.CUSTOM_INPUT_RESOLUTION.TITLE", "CUSTOM OUTPUT WIDTH"),
    (
        "SETTINGS.CUSTOM_INPUT_RESOLUTION.DESCRIPTION",
        "Use a custom width for the output images. The height will be adjusted automatically. Enabling this will override the scale setting.",
    ),
    ("SETTINGS.GPU_ID_INPUT.TITLE", "GPU ID"),
    (
        "SETTINGS.GPU_ID_INPUT.DESCRIPTION",
        "Leave empty for auto-selection, or specify Vulkan GPU ID (e.g. 0 or 0,1).",
    ),
    (
        "SETTINGS.GPU_ID_INPUT.ADDITIONAL_DESCRIPTION",
        "Enable performance mode on Windows for better results.",
    ),
    ("SETTINGS.IMAGE_FORMAT.TITLE", "SAVE IMAGE AS"),
    ("SETTINGS.IMAGE_FORMAT.PNG", "PNG"),
    ("SETTINGS.IMAGE_FORMAT.JPG", "JPG"),
    ("SETTINGS.IMAGE_FORMAT.WEBP", "WEBP"),
    ("SETTINGS.COPY_METADATA.TITLE", "COPY IMAGE METADATA"),
    (
        "SETTINGS.COPY_METADATA.DESCRIPTION",
        "Keep original image metadata (EXIF) in the upscaled image.",
    ),
    (
        "SETTINGS.COPY_METADATA.SUGGEST_JPG_TITLE",
        "Recommended Format Change",
    ),
    (
        "SETTINGS.COPY_METADATA.SUGGEST_JPG_DESCRIPTION",
        "For better metadata compatibility across different systems, we recommend using JPG format. Would you like to change?",
    ),
    ("SETTINGS.COPY_METADATA.CHANGE_TO_JPG", "Change to JPG"),
    (
        "SETTINGS.COPY_METADATA.KEEP_CURRENT_FORMAT",
        "Keep Current Format",
    ),
    ("SETTINGS.IMAGE_SCALE.TITLE", "Image Scale"),
    (
        "SETTINGS.IMAGE_SCALE.DESCRIPTION",
        "Anything above 4X (except 16X Double Upscale) only resizes the image and does not use AI upscaling.",
    ),
    (
        "SETTINGS.IMAGE_SCALE.WARNING",
        "Anything above 5X may cause performance issues on some devices!",
    ),
    ("SETTINGS.LOG_AREA.ON_COPY", "COPIED"),
    ("SETTINGS.LOG_AREA.BUTTON_TITLE", "COPY LOGS"),
    ("SETTINGS.LOG_AREA.NO_LOGS", "No logs to show"),
    ("SETTINGS.OVERWRITE_TOGGLE.TITLE", "OVERWRITE PREVIOUS UPSCALE"),
    (
        "SETTINGS.OVERWRITE_TOGGLE.DESCRIPTION",
        "If enabled, UpscalePeak will process the image again instead of loading it directly.",
    ),
    ("SETTINGS.RESET_SETTINGS.BUTTON_TITLE", "RESET UPSCALEPEAK"),
    ("SETTINGS.RESET_SETTINGS.ALERT", "UpscalePeak settings have been reset."),
    ("SETTINGS.SAVE_OUTPUT_FOLDER.TITLE", "SAVE OUTPUT FOLDER"),
    (
        "SETTINGS.SAVE_OUTPUT_FOLDER.DESCRIPTION",
        "If enabled, the output folder will be remembered between sessions.",
    ),
    ("SETTINGS.THEME.TITLE", "UPSCALEPEAK THEME"),
    ("SETTINGS.THEME.DARK", "Midnight Lavender"),
    ("SETTINGS.THEME.LIGHT", "Crisp Light"),
    ("SETTINGS.LANGUAGE.TITLE", "UPSCALEPEAK LANGUAGE"),
    ("SETTINGS.CUSTOM_TILE_SIZE.TITLE", "CUSTOM TILE SIZE"),
    (
        "SETTINGS.CUSTOM_TILE_SIZE.DESCRIPTION",
        "Use a custom tile size for segmenting the image. Set 0 for automatic tiling.",
    ),
    ("SETTINGS.TURN_OFF_NOTIFICATIONS.TITLE", "TURN OFF NOTIFICATIONS"),
    (
        "SETTINGS.TURN_OFF_NOTIFICATIONS.DESCRIPTION",
        "If enabled, UpscalePeak will not send any system notifications on success or failure.",
    ),
    ("SETTINGS.TTA_MODE.TITLE", "TTA Mode"),
    (
        "SETTINGS.TTA_MODE.DESCRIPTION",
        "Enable Test Time Augmentation for better results, such as removing artifacts BUT this will increase the processing time by 8x!",
    ),
    ("SETTINGS.SYSTEM_INFO.TITLE", "System Info"),
    ("APP.BATCH_MODE.TITLE", "Batch Upscale"),
    (
        "APP.BATCH_MODE.DESCRIPTION",
        "This will let you UpscalePeak all files in a folder at once",
    ),
    ("APP.FILE_SELECTION.TITLE", "Step 1"),
    ("APP.FILE_SELECTION.BATCH_MODE_TYPE", "Select Folder"),
    ("APP.FILE_SELECTION.SINGLE_MODE_TYPE", "Select Image"),
    ("APP.MODEL_SELECTION.TITLE", "Step 2"),
    ("APP.MODEL_SELECTION.DESCRIPTION", "Select AI Model"),
    (
        "APP.MODEL_SELECTION.IMPORTED_CUSTOM_MODELS",
        "Imported Custom Models",
    ),
    ("APP.MODEL_SELECTION.BEFORE", "Before"),
    ("APP.MODEL_SELECTION.AFTER", "After"),
    ("APP.MODEL_SELECTION.ZOOM", "Zoom"),
    ("APP.MODEL_SELECTION.MODELS.animesharp-4x.NAME", "AnimeSharp"),
    (
        "APP.MODEL_SELECTION.MODELS.animesharp-4x.DESCRIPTION",
        "High-precision 4x model (Kim2091 AnimeSharp) for crisp anime, line art, and illustrations.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.ultramix-balanced-4x.NAME",
        "Ultramix (Non-Commercial)",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.ultramix-balanced-4x.DESCRIPTION",
        "For natural images with a balance of sharpness and detail.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.esrgan-animesharp-4x.NAME",
        "ESRGAN AnimeSharp 4x",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.esrgan-animesharp-4x.DESCRIPTION",
        "Sharp 4x upscaling tailored for anime, illustrations, and crisp line art.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.esrgan-ultramix-balanced-4x.NAME",
        "ESRGAN UltraMix Balanced 4x",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.esrgan-ultramix-balanced-4x.DESCRIPTION",
        "Balanced 4x ESRGAN model preserving natural textures with clean details.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.realesr-general-v3-4x.NAME",
        "RealESR General v3 4x",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.realesr-general-v3-4x.DESCRIPTION",
        "Fast, lightweight 4x general-purpose upscaler for everyday photos and graphics.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.realesr-general-wdn-v3-4x.NAME",
        "RealSR General WDN v3 4x",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.realesr-general-wdn-v3-4x.DESCRIPTION",
        "4x general-purpose upscaler with built-in Wavelet Denoise (WDN) for noisy or compressed photos.",
    ),
    ("APP.DOUBLE_UPSCALE.TITLE", "Double Upscale"),
    (
        "APP.DOUBLE_UPSCALE.DESCRIPTION",
        "Enable this option to run upscale twice on an image. Note that this may cause a significant increase in processing time.",
    ),
    ("APP.OUTPUT_PATH_SELECTION.TITLE", "Step 3"),
    ("APP.OUTPUT_PATH_SELECTION.NOT_SELECTED", "Not Selected"),
    (
        "APP.OUTPUT_PATH_SELECTION.DEFAULT_IMG_PATH",
        "Defaults to Image's path",
    ),
    (
        "APP.OUTPUT_PATH_SELECTION.DEFAULT_FOLDER_PATH",
        "Defaults to Folder's path",
    ),
    ("APP.OUTPUT_PATH_SELECTION.BUTTON_TITLE", "Set Output Folder"),
    ("APP.SCALE_SELECTION.TITLE", "Step 4"),
    ("APP.SCALE_SELECTION.FROM_TITLE", "UpscalePeak from "),
    ("APP.SCALE_SELECTION.TO_TITLE", " to "),
    (
        "APP.SCALE_SELECTION.NO_OUTPUT_FOLDER_ALERT",
        "Please select an output folder first",
    ),
    ("APP.SCALE_SELECTION.START_BUTTON_TITLE", "UpscalePeak"),
    ("APP.SCALE_SELECTION.IN_PROGRESS_BUTTON_TITLE", "Upscaling..."),
    ("APP.MORE_OPTIONS_DRAWER.RESET_BUTTON_TITLE", "Reset Image"),
    ("APP.MORE_OPTIONS_DRAWER.LENS_VIEW_TITLE", "Lens View"),
    ("APP.MORE_OPTIONS_DRAWER.SLIDER_VIEW_TITLE", "Slider View"),
    ("APP.MORE_OPTIONS_DRAWER.ZOOM_AMOUNT_TITLE", "Zoom Amount"),
    ("APP.MORE_OPTIONS_DRAWER.TOTAL_UPSCALES", "Total Upscales"),
    ("APP.MORE_OPTIONS_DRAWER.TOTAL_BATCH_UPSCALES", "Total Batch Upscales"),
    ("APP.MORE_OPTIONS_DRAWER.TOTAL_IMAGE_UPSCALES", "Total Image Upscales"),
    (
        "APP.MORE_OPTIONS_DRAWER.TOTAL_DOUBLE_UPSCALES",
        "Total Double Upscales",
    ),
    ("APP.MORE_OPTIONS_DRAWER.AVERAGE_UPSCALE_TIME", "Average Upscale Time"),
    (
        "APP.MORE_OPTIONS_DRAWER.LAST_UPSCALE_DURATION",
        "Last Upscale Duration",
    ),
    (
        "APP.PROGRESS_BAR.BATCH_UPSCALE_IN_PROGRESS_TITLE",
        "Batch Upscale In Progress:",
    ),
    ("APP.PROGRESS_BAR.IN_PROGRESS_TITLE", "Doing the UpscalePeak magic..."),
    ("APP.PROGRESS_BAR.STOP_BUTTON_TITLE", "STOP"),
    ("APP.RESET_BUTTON_TITLE", "Reset"),
    ("APP.RIGHT_PANE_INFO.SELECT_FOLDER", "Select a Folder"),
    ("APP.RIGHT_PANE_INFO.SELECT_IMAGE", "Select an Image"),
    (
        "APP.RIGHT_PANE_INFO.SELECT_FOLDER_DESCRIPTION",
        "Make sure that the folder contains PNG, JPG, JPEG or WEBP images.",
    ),
    (
        "APP.RIGHT_PANE_INFO.SELECT_IMAGES_DESCRIPTION",
        "Select or drag and drop a PNG, JPG, JPEG or WEBP image.",
    ),
    (
        "APP.RIGHT_PANE_INFO.PASTE_IMAGE_DESCRIPTION",
        "Hit Ctrl+V to Paste image from Clipboard",
    ),
    ("APP.PROGRESS.PROCESSING_TITLE", "Processing the image..."),
    (
        "APP.PROGRESS.SCALING_CONVERTING_TITLE",
        "Scaling and converting image...",
    ),
    ("APP.PROGRESS.WAIT_TITLE", "Hold on..."),
    ("APP.PROGRESS.SUCCESS_TITLE", "UpscalePeak Successful!"),
    ("APP.PROGRESS.BATCH.SELECTED_FOLDER_TITLE", "Selected folder:"),
    ("APP.PROGRESS.BATCH.DONE_TITLE", "All done!"),
    (
        "APP.PROGRESS.BATCH.OPEN_UPSCALED_FOLDER_TITLE",
        "Open UpscalePeaked Folder",
    ),
    ("APP.PROGRESS.COPY_IMAGE_BUTTON_TITLE", "Copy Image"),
    ("APP.PROGRESS.COPY_IMAGE_SUCCESS_TITLE", "Copied"),
    (
        "APP.PROGRESS.COPY_IMAGE_SUCCESS_DESCRIPTION",
        "Upscaled image copied to clipboard.",
    ),
    ("APP.SLIDER.ORIGINAL_TITLE", "Original"),
    ("APP.SLIDER.UPSCALED_TITLE", "Upscaled"),
    ("APP.DIALOG_BOX.CLOSE", "Close"),
    ("ERRORS.GPU_ERROR.TITLE", "GPU Error"),
    (
        "ERRORS.GPU_ERROR.DESCRIPTION",
        "Ran into an issue with the GPU. Check your GPU ID or Vulkan drivers.",
    ),
    ("ERRORS.READ_WRITE_ERROR.TITLE", "Read/Write Error"),
    (
        "ERRORS.READ_WRITE_ERROR.DESCRIPTION",
        "Make sure that the path is correct and you have proper read/write permissions.",
    ),
    ("ERRORS.TILE_SIZE_ERROR.TITLE", "Tile Size Error"),
    (
        "ERRORS.TILE_SIZE_ERROR.DESCRIPTION",
        "The tile size is wrong. Please change the tile size in the settings or set to 0.",
    ),
    ("ERRORS.EXCEPTION_ERROR.TITLE", "Exception Error"),
    (
        "ERRORS.EXCEPTION_ERROR.DESCRIPTION",
        "UpscalePeak encountered an error while executing upscalepeak-bin. Check the logs for details.",
    ),
    ("ERRORS.GENERIC_ERROR.TITLE", "Error"),
    ("ERRORS.NO_OUTPUT_FOLDER_ERROR.TITLE", "Set Output Folder"),
    (
        "ERRORS.NO_OUTPUT_FOLDER_ERROR.DESCRIPTION",
        "Please select an output folder first",
    ),
    ("ERRORS.INVALID_IMAGE_ERROR.TITLE", "Invalid Image"),
    (
        "ERRORS.INVALID_IMAGE_ERROR.DESCRIPTION",
        "Please select or paste an image with a valid extension like PNG, JPG, JPEG, JFIF or WEBP.",
    ),
    (
        "ERRORS.INVALID_IMAGE_ERROR.CLIPBOARD_DESCRIPTION",
        "No Image file found in Clipboard to paste!",
    ),
    ("ERRORS.NO_IMAGE_ERROR.TITLE", "No image selected"),
    (
        "ERRORS.NO_IMAGE_ERROR.DESCRIPTION",
        "Please select an image to upscale",
    ),
    ("ERRORS.METADATA_ERROR.TITLE", "Metadata Copy Error"),
    (
        "ERRORS.METADATA_ERROR.DESCRIPTION",
        "Could not copy metadata from the original image to the generated image.",
    ),
    ("WARNING.GENERIC_WARNING.TITLE", "Warning"),
    ("WARNING.METADATA_FORMAT.TITLE", "Metadata Warning"),
    (
        "WARNING.METADATA_FORMAT.DESCRIPTION",
        "On some systems, metadata may not be visible in formats other than JPG.",
    ),
];

const ID_ENTRIES: &[(&str, &str)] = &[
    ("TITLE", "UpscalePeak"),
    ("HEADER.DESCRIPTION", "Peningkat Gambar AI"),
    ("SETTINGS.TITLE", "Pengaturan"),
    ("SETTINGS.CHANGE_LANGUAGE.TITLE", "Ubah Bahasa"),
    ("SETTINGS.IMAGE_COMPRESSION.TITLE", "Kompresi Gambar"),
    (
        "SETTINGS.IMAGE_COMPRESSION.DESCRIPTION",
        "Kompresi PNG bersifat lossless, sehingga mungkin tidak mengurangi ukuran file secara signifikan dan nilai kompresi yang lebih tinggi dapat mempengaruhi kinerja. Kompresi JPG dan WebP bersifat lossy.",
    ),
    ("SETTINGS.CUSTOM_MODELS.TITLE", "TAMBAHKAN MODEL KUSTOM"),
    ("SETTINGS.CUSTOM_MODELS.BUTTON_FOLDER", "Pilih Folder"),
    (
        "SETTINGS.CUSTOM_MODELS.DESCRIPTION",
        "Anda dapat menambahkan model NCNN (.param + .bin) atau ONNX (.onnx) Anda sendiri dengan mudah.",
    ),
    ("SETTINGS.CUSTOM_INPUT_RESOLUTION.TITLE", "LEBAR OUTPUT KUSTOM"),
    (
        "SETTINGS.CUSTOM_INPUT_RESOLUTION.DESCRIPTION",
        "Gunakan lebar khusus untuk gambar output. Tinggi akan disesuaikan secara otomatis. Mengaktifkan ini akan menimpa pengaturan skala.",
    ),
    ("SETTINGS.GPU_ID_INPUT.TITLE", "ID GPU"),
    (
        "SETTINGS.GPU_ID_INPUT.DESCRIPTION",
        "Kosongkan untuk pemilihan otomatis, atau tentukan ID GPU Vulkan (misal 0 atau 0,1).",
    ),
    (
        "SETTINGS.GPU_ID_INPUT.ADDITIONAL_DESCRIPTION",
        "Aktifkan mode kinerja tinggi di Windows untuk hasil yang lebih baik.",
    ),
    ("SETTINGS.IMAGE_FORMAT.TITLE", "SIMPAN GAMBAR SEBAGAI"),
    ("SETTINGS.IMAGE_FORMAT.PNG", "PNG"),
    ("SETTINGS.IMAGE_FORMAT.JPG", "JPG"),
    ("SETTINGS.IMAGE_FORMAT.WEBP", "WEBP"),
    ("SETTINGS.COPY_METADATA.TITLE", "SALIN METADATA GAMBAR"),
    (
        "SETTINGS.COPY_METADATA.DESCRIPTION",
        "Pertahankan metadata gambar asli (EXIF) dalam gambar yang ditingkatkan.",
    ),
    (
        "SETTINGS.COPY_METADATA.SUGGEST_JPG_TITLE",
        "Rekomendasi Perubahan Format",
    ),
    (
        "SETTINGS.COPY_METADATA.SUGGEST_JPG_DESCRIPTION",
        "Untuk kompatibilitas metadata yang lebih baik di berbagai sistem, kami menyarankan menggunakan format JPG. Apakah Anda ingin mengubah?",
    ),
    ("SETTINGS.COPY_METADATA.CHANGE_TO_JPG", "Ubah ke JPG"),
    (
        "SETTINGS.COPY_METADATA.KEEP_CURRENT_FORMAT",
        "Pertahankan Format Saat Ini",
    ),
    ("SETTINGS.IMAGE_SCALE.TITLE", "Skala Gambar"),
    (
        "SETTINGS.IMAGE_SCALE.DESCRIPTION",
        "Apa pun di atas 4X (kecuali 16X Double Upscale) hanya mengubah ukuran gambar dan tidak menggunakan peningkatan AI.",
    ),
    (
        "SETTINGS.IMAGE_SCALE.WARNING",
        "Nilai di atas 5X dapat menyebabkan masalah kinerja pada beberapa perangkat!",
    ),
    ("SETTINGS.LOG_AREA.ON_COPY", "DISALIN"),
    ("SETTINGS.LOG_AREA.BUTTON_TITLE", "SALIN LOG"),
    ("SETTINGS.LOG_AREA.NO_LOGS", "Tidak ada log untuk ditampilkan"),
    ("SETTINGS.OVERWRITE_TOGGLE.TITLE", "TIMPA UPSCALE SEBELUMNYA"),
    (
        "SETTINGS.OVERWRITE_TOGGLE.DESCRIPTION",
        "Jika diaktifkan, UpscalePeak akan memproses gambar itu lagi alih-alih memuatnya secara langsung.",
    ),
    ("SETTINGS.RESET_SETTINGS.BUTTON_TITLE", "RESET UPSCALEPEAK"),
    ("SETTINGS.RESET_SETTINGS.ALERT", "Pengaturan UpscalePeak telah direset."),
    ("SETTINGS.SAVE_OUTPUT_FOLDER.TITLE", "SIMPAN FOLDER OUTPUT"),
    (
        "SETTINGS.SAVE_OUTPUT_FOLDER.DESCRIPTION",
        "Jika diaktifkan, folder output akan diingat antara sesi.",
    ),
    ("SETTINGS.THEME.TITLE", "TEMA UPSCALEPEAK"),
    ("SETTINGS.THEME.DARK", "Gelap Midnight Lavender"),
    ("SETTINGS.THEME.LIGHT", "Terang Crisp"),
    ("SETTINGS.LANGUAGE.TITLE", "BAHASA UPSCALEPEAK"),
    ("SETTINGS.CUSTOM_TILE_SIZE.TITLE", "UKURAN TILE KUSTOM"),
    (
        "SETTINGS.CUSTOM_TILE_SIZE.DESCRIPTION",
        "Gunakan ukuran tile kustom untuk membagi gambar. Setel 0 untuk pemotongan otomatis.",
    ),
    ("SETTINGS.TURN_OFF_NOTIFICATIONS.TITLE", "MATIKAN NOTIFIKASI"),
    (
        "SETTINGS.TURN_OFF_NOTIFICATIONS.DESCRIPTION",
        "Jika diaktifkan, UpscalePeak tidak akan mengirim pemberitahuan sistem apapun ketika berhasil ataupun gagal.",
    ),
    ("SETTINGS.TTA_MODE.TITLE", "Mode TTA"),
    (
        "SETTINGS.TTA_MODE.DESCRIPTION",
        "Aktifkan Test Time Augmentation untuk hasil yang lebih baik, seperti menghilangkan artefak TAPI ini akan meningkatkan waktu pengolahan hingga 8x!",
    ),
    ("SETTINGS.SYSTEM_INFO.TITLE", "Info Sistem"),
    ("APP.BATCH_MODE.TITLE", "UpscalePeak Massal"),
    (
        "APP.BATCH_MODE.DESCRIPTION",
        "Ini akan memungkinkan Anda untuk UpscalePeak semua file dalam folder sekaligus",
    ),
    ("APP.FILE_SELECTION.TITLE", "Langkah 1"),
    ("APP.FILE_SELECTION.BATCH_MODE_TYPE", "Pilih Folder"),
    ("APP.FILE_SELECTION.SINGLE_MODE_TYPE", "Pilih Gambar"),
    ("APP.MODEL_SELECTION.TITLE", "Langkah 2"),
    ("APP.MODEL_SELECTION.DESCRIPTION", "Pilih Model AI"),
    (
        "APP.MODEL_SELECTION.IMPORTED_CUSTOM_MODELS",
        "Model Kustom yang Diimpor",
    ),
    ("APP.MODEL_SELECTION.BEFORE", "Sebelum"),
    ("APP.MODEL_SELECTION.AFTER", "Sesudah"),
    ("APP.MODEL_SELECTION.ZOOM", "Perbesar"),
    ("APP.MODEL_SELECTION.MODELS.animesharp-4x.NAME", "AnimeSharp"),
    (
        "APP.MODEL_SELECTION.MODELS.animesharp-4x.DESCRIPTION",
        "Model 4x presisi tinggi (Kim2091 AnimeSharp) untuk anime, line art, dan ilustrasi tajam.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.ultramix-balanced-4x.NAME",
        "Ultramix (Non-Komersial)",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.ultramix-balanced-4x.DESCRIPTION",
        "Untuk gambar natural dengan keseimbangan ketajaman dan detail.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.esrgan-animesharp-4x.NAME",
        "ESRGAN AnimeSharp 4x",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.esrgan-animesharp-4x.DESCRIPTION",
        "Upscaling 4x tajam khusus untuk anime, ilustrasi, dan garis bersih.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.esrgan-ultramix-balanced-4x.NAME",
        "ESRGAN UltraMix Balanced 4x",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.esrgan-ultramix-balanced-4x.DESCRIPTION",
        "Model ESRGAN 4x seimbang yang menjaga tekstur alami dengan detail bersih.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.realesr-general-v3-4x.NAME",
        "RealESR General v3 4x",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.realesr-general-v3-4x.DESCRIPTION",
        "Upscaler 4x cepat dan ringan untuk foto dan grafis sehari-hari.",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.realesr-general-wdn-v3-4x.NAME",
        "RealSR General WDN v3 4x",
    ),
    (
        "APP.MODEL_SELECTION.MODELS.realesr-general-wdn-v3-4x.DESCRIPTION",
        "Upscaler serbaguna 4x dengan Wavelet Denoise (WDN) bawaan untuk foto berbintik atau terkompresi.",
    ),
    ("APP.DOUBLE_UPSCALE.TITLE", "Double Upscale"),
    (
        "APP.DOUBLE_UPSCALE.DESCRIPTION",
        "Aktifkan opsi ini untuk menjalankan upscalepeak dua kali pada gambar. Ini dapat meningkatkan waktu pengolahan secara signifikan.",
    ),
    ("APP.OUTPUT_PATH_SELECTION.TITLE", "Langkah 3"),
    ("APP.OUTPUT_PATH_SELECTION.NOT_SELECTED", "Tidak Dipilih"),
    (
        "APP.OUTPUT_PATH_SELECTION.DEFAULT_IMG_PATH",
        "Default ke lokasi Gambar",
    ),
    (
        "APP.OUTPUT_PATH_SELECTION.DEFAULT_FOLDER_PATH",
        "Default ke lokasi Folder",
    ),
    ("APP.OUTPUT_PATH_SELECTION.BUTTON_TITLE", "Setel Folder Output"),
    ("APP.SCALE_SELECTION.TITLE", "Langkah 4"),
    ("APP.SCALE_SELECTION.FROM_TITLE", "UpscalePeak dari "),
    ("APP.SCALE_SELECTION.TO_TITLE", " ke "),
    (
        "APP.SCALE_SELECTION.NO_OUTPUT_FOLDER_ALERT",
        "Silakan pilih folder output terlebih dahulu",
    ),
    ("APP.SCALE_SELECTION.START_BUTTON_TITLE", "UpscalePeak"),
    ("APP.SCALE_SELECTION.IN_PROGRESS_BUTTON_TITLE", "Memproses..."),
    ("APP.MORE_OPTIONS_DRAWER.RESET_BUTTON_TITLE", "Reset Gambar"),
    ("APP.MORE_OPTIONS_DRAWER.LENS_VIEW_TITLE", "Tampilan Lensa"),
    ("APP.MORE_OPTIONS_DRAWER.SLIDER_VIEW_TITLE", "Tampilan Slider"),
    ("APP.MORE_OPTIONS_DRAWER.ZOOM_AMOUNT_TITLE", "Jumlah Pembesaran"),
    ("APP.MORE_OPTIONS_DRAWER.TOTAL_UPSCALES", "Total UpscalePeak"),
    ("APP.MORE_OPTIONS_DRAWER.TOTAL_BATCH_UPSCALES", "Total UpscalePeak Massal"),
    ("APP.MORE_OPTIONS_DRAWER.TOTAL_IMAGE_UPSCALES", "Total UpscalePeak Gambar"),
    (
        "APP.MORE_OPTIONS_DRAWER.TOTAL_DOUBLE_UPSCALES",
        "Total Double Upscale",
    ),
    ("APP.MORE_OPTIONS_DRAWER.AVERAGE_UPSCALE_TIME", "Waktu Rata-rata UpscalePeak"),
    (
        "APP.MORE_OPTIONS_DRAWER.LAST_UPSCALE_DURATION",
        "Durasi UpscalePeak Terakhir",
    ),
    (
        "APP.PROGRESS_BAR.BATCH_UPSCALE_IN_PROGRESS_TITLE",
        "UpscalePeak Massal Sedang Berlangsung:",
    ),
    ("APP.PROGRESS_BAR.IN_PROGRESS_TITLE", "Melakukan sihir UpscalePeak..."),
    ("APP.PROGRESS_BAR.STOP_BUTTON_TITLE", "HENTIKAN"),
    ("APP.RESET_BUTTON_TITLE", "Reset"),
    ("APP.RIGHT_PANE_INFO.SELECT_FOLDER", "Pilih Folder"),
    ("APP.RIGHT_PANE_INFO.SELECT_IMAGE", "Pilih Gambar"),
    (
        "APP.RIGHT_PANE_INFO.SELECT_FOLDER_DESCRIPTION",
        "Pastikan folder berisi gambar PNG, JPG, JPEG atau WEBP.",
    ),
    (
        "APP.RIGHT_PANE_INFO.SELECT_IMAGES_DESCRIPTION",
        "Pilih atau seret dan lepas gambar PNG, JPG, JPEG atau WEBP.",
    ),
    (
        "APP.RIGHT_PANE_INFO.PASTE_IMAGE_DESCRIPTION",
        "Tekan Ctrl+V untuk Menempel gambar dari Clipboard",
    ),
    ("APP.PROGRESS.PROCESSING_TITLE", "Memproses gambar..."),
    (
        "APP.PROGRESS.SCALING_CONVERTING_TITLE",
        "Memperbesar dan mengonversi gambar...",
    ),
    ("APP.PROGRESS.WAIT_TITLE", "Tunggu sebentar..."),
    ("APP.PROGRESS.SUCCESS_TITLE", "UpscalePeak Berhasil!"),
    ("APP.PROGRESS.BATCH.SELECTED_FOLDER_TITLE", "Folder yang dipilih:"),
    ("APP.PROGRESS.BATCH.DONE_TITLE", "Semua selesai!"),
    (
        "APP.PROGRESS.BATCH.OPEN_UPSCALED_FOLDER_TITLE",
        "Buka Folder UpscalePeak",
    ),
    ("APP.PROGRESS.COPY_IMAGE_BUTTON_TITLE", "Salin Gambar"),
    ("APP.PROGRESS.COPY_IMAGE_SUCCESS_TITLE", "Disalin"),
    (
        "APP.PROGRESS.COPY_IMAGE_SUCCESS_DESCRIPTION",
        "Gambar hasil upscale disalin ke clipboard.",
    ),
    ("APP.SLIDER.ORIGINAL_TITLE", "Asli"),
    ("APP.SLIDER.UPSCALED_TITLE", "UpscalePeak"),
    ("APP.DIALOG_BOX.CLOSE", "Tutup"),
    ("ERRORS.GPU_ERROR.TITLE", "Galat GPU"),
    (
        "ERRORS.GPU_ERROR.DESCRIPTION",
        "Mengalami masalah dengan GPU. Periksa ID GPU atau driver Vulkan Anda.",
    ),
    ("ERRORS.READ_WRITE_ERROR.TITLE", "Galat Baca/Tulis"),
    (
        "ERRORS.READ_WRITE_ERROR.DESCRIPTION",
        "Pastikan lokasi benar dan Anda memiliki izin baca/tulis yang tepat.",
    ),
    ("ERRORS.TILE_SIZE_ERROR.TITLE", "Galat Ukuran Tile"),
    (
        "ERRORS.TILE_SIZE_ERROR.DESCRIPTION",
        "Ukuran tile salah. Silakan ubah ukuran tile di pengaturan atau setel ke 0.",
    ),
    ("ERRORS.EXCEPTION_ERROR.TITLE", "Galat Sistem"),
    (
        "ERRORS.EXCEPTION_ERROR.DESCRIPTION",
        "UpscalePeak mengalami galat saat menjalankan upscalepeak-bin. Periksa log untuk detail lebih lanjut.",
    ),
    ("ERRORS.GENERIC_ERROR.TITLE", "Galat"),
    ("ERRORS.NO_OUTPUT_FOLDER_ERROR.TITLE", "Setel Folder Output"),
    (
        "ERRORS.NO_OUTPUT_FOLDER_ERROR.DESCRIPTION",
        "Silakan pilih folder output terlebih dahulu",
    ),
    ("ERRORS.INVALID_IMAGE_ERROR.TITLE", "Gambar Tidak Valid"),
    (
        "ERRORS.INVALID_IMAGE_ERROR.DESCRIPTION",
        "Silakan pilih atau tempel gambar dengan ekstensi yang valid seperti PNG, JPG, JPEG, JFIF atau WEBP.",
    ),
    (
        "ERRORS.INVALID_IMAGE_ERROR.CLIPBOARD_DESCRIPTION",
        "Tidak ada file gambar ditemukan di Clipboard untuk ditempel!",
    ),
    ("ERRORS.NO_IMAGE_ERROR.TITLE", "Tidak ada gambar yang dipilih"),
    (
        "ERRORS.NO_IMAGE_ERROR.DESCRIPTION",
        "Silakan pilih gambar untuk ditingkatkan kualitasnya",
    ),
    ("ERRORS.METADATA_ERROR.TITLE", "Kesalahan Penyalinan Metadata"),
    (
        "ERRORS.METADATA_ERROR.DESCRIPTION",
        "Tidak dapat menyalin metadata dari gambar asli ke gambar yang dihasilkan.",
    ),
    ("WARNING.GENERIC_WARNING.TITLE", "Peringatan"),
    ("WARNING.METADATA_FORMAT.TITLE", "Peringatan Metadata"),
    (
        "WARNING.METADATA_FORMAT.DESCRIPTION",
        "Pada beberapa sistem, metadata mungkin tidak terlihat dalam format selain JPG.",
    ),
];

fn lookup(entries: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    entries
        .iter()
        .find_map(|&(k, v)| if k == key { Some(v) } else { None })
}

/// Looks up the localized string for `key` in `lang`, falling back to English if absent.
pub fn tr(lang: Language, key: &str) -> &'static str {
    let primary = match lang {
        Language::En => EN_ENTRIES,
        Language::Id => ID_ENTRIES,
    };
    lookup(primary, key)
        .or_else(|| lookup(EN_ENTRIES, key))
        .unwrap_or("")
}

/// Verifies key parity between the English and Indonesian dictionaries.
pub fn check_key_parity() -> I18nParityReport {
    let en_keys: BTreeSet<&str> = EN_ENTRIES.iter().map(|&(k, _)| k).collect();
    let id_keys: BTreeSet<&str> = ID_ENTRIES.iter().map(|&(k, _)| k).collect();

    let missing_in_id: Vec<String> = en_keys
        .difference(&id_keys)
        .map(|s| (*s).to_string())
        .collect();
    let missing_in_en: Vec<String> = id_keys
        .difference(&en_keys)
        .map(|s| (*s).to_string())
        .collect();

    let parity = en_keys.len() == EN_ENTRIES.len()
        && id_keys.len() == ID_ENTRIES.len()
        && missing_in_id.is_empty()
        && missing_in_en.is_empty();

    I18nParityReport {
        en_count: en_keys.len(),
        id_count: id_keys.len(),
        missing_in_id,
        missing_in_en,
        parity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_i18n_en_id_key_parity_and_minimum_count() {
        let report = check_key_parity();
        assert!(report.parity, "Missing keys: {report:?}");
        assert_eq!(report.en_count, report.id_count);
        assert!(report.en_count >= 45);
    }

    #[test]
    fn test_tr_translations_and_fallback() {
        assert_eq!(tr(Language::En, "SETTINGS.TITLE"), "Settings");
        assert_eq!(tr(Language::Id, "SETTINGS.TITLE"), "Pengaturan");
        assert_eq!(tr(Language::En, "APP.FILE_SELECTION.SINGLE_MODE_TYPE"), "Select Image");
        assert_eq!(tr(Language::Id, "APP.FILE_SELECTION.SINGLE_MODE_TYPE"), "Pilih Gambar");
        assert_eq!(
            tr(Language::En, "APP.MODEL_SELECTION.MODELS.realesr-general-wdn-v3-4x.NAME"),
            "RealSR General WDN v3 4x"
        );
        assert!(
            !tr(Language::Id, "APP.MODEL_SELECTION.MODELS.realesr-general-wdn-v3-4x.DESCRIPTION")
                .is_empty()
        );
        assert_eq!(tr(Language::Id, "NONEXISTENT.KEY"), "");
    }
}
