#include <android/asset_manager.h>
#include <android/asset_manager_jni.h>
#include <android/log.h>
#include <jni.h>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <string>
#include <vector>

#include "cpu.h"
#include "gpu.h"
#include "net.h"

namespace {

constexpr const char* kLogTag = "UpscalePeakNative";
std::atomic<bool> g_cancel_requested{false};
std::once_flag g_gpu_init_once;
bool g_gpu_initialized = false;

void ensure_gpu_instance() {
    std::call_once(g_gpu_init_once, []() {
        const int rc = ncnn::create_gpu_instance();
        g_gpu_initialized = (rc == 0 && ncnn::get_gpu_count() > 0);
        __android_log_print(
            ANDROID_LOG_INFO,
            kLogTag,
            "ncnn::create_gpu_instance rc=%d gpu_count=%d",
            rc,
            ncnn::get_gpu_count());
    });
}

jobject make_result(
    JNIEnv* env,
    bool success,
    bool used_vulkan,
    bool cancelled,
    int out_w,
    int out_h,
    const char* error_msg) {
    jclass cls = env->FindClass("com/upscalepeak/app/core/NativeUpscaleResult");
    jmethodID ctor = env->GetMethodID(cls, "<init>", "(ZZZIILjava/lang/String;)V");
    jstring jerr = error_msg ? env->NewStringUTF(error_msg) : nullptr;
    jobject obj = env->NewObject(
        cls,
        ctor,
        static_cast<jboolean>(success ? JNI_TRUE : JNI_FALSE),
        static_cast<jboolean>(used_vulkan ? JNI_TRUE : JNI_FALSE),
        static_cast<jboolean>(cancelled ? JNI_TRUE : JNI_FALSE),
        static_cast<jint>(out_w),
        static_cast<jint>(out_h),
        jerr);
    if (jerr) env->DeleteLocalRef(jerr);
    env->DeleteLocalRef(cls);
    return obj;
}

void report_progress(JNIEnv* env, jobject listener, jmethodID on_progress, float pct) {
    if (!listener || !on_progress) return;
    const float clamped = std::clamp(pct, 0.0f, 100.0f);
    env->CallVoidMethod(listener, on_progress, static_cast<jfloat>(clamped));
}

bool run_single_tile(
    const ncnn::Net& net,
    const char* in_blob,
    const char* out_blob,
    const uint8_t* tile_rgb,
    int tile_w,
    int tile_h,
    bool tta_mode,
    int expected_scale,
    std::vector<uint8_t>& out_rgb,
    int& out_w,
    int& out_h) {
    const float norm_vals[3] = {1.0f / 255.0f, 1.0f / 255.0f, 1.0f / 255.0f};
    const float denorm_vals[3] = {255.0f, 255.0f, 255.0f};

    auto infer_once = [&](const uint8_t* rgb_ptr, ncnn::Mat& out_mat) -> bool {
        ncnn::Mat in_mat = ncnn::Mat::from_pixels(rgb_ptr, ncnn::Mat::PIXEL_RGB, tile_w, tile_h);
        in_mat.substract_mean_normalize(nullptr, norm_vals);

        ncnn::Extractor ex = net.create_extractor();
        if (ex.input(in_blob, in_mat) != 0) return false;
        if (ex.extract(out_blob, out_mat) != 0) return false;
        return !out_mat.empty();
    };

    ncnn::Mat base_out;
    if (!infer_once(tile_rgb, base_out)) {
        return false;
    }

    out_w = base_out.w;
    out_h = base_out.h;
    if (out_w <= 0 || out_h <= 0) {
        return false;
    }
    if (expected_scale > 0 && (out_w < tile_w || out_h < tile_h)) {
        return false;
    }

    if (tta_mode) {
        std::vector<uint8_t> flipped_in(static_cast<size_t>(tile_w) * tile_h * 3);
        for (int y = 0; y < tile_h; ++y) {
            const uint8_t* src_row = tile_rgb + static_cast<size_t>(y) * tile_w * 3;
            uint8_t* dst_row = flipped_in.data() + static_cast<size_t>(y) * tile_w * 3;
            for (int x = 0; x < tile_w; ++x) {
                const int sx = (tile_w - 1 - x) * 3;
                const int dx = x * 3;
                dst_row[dx] = src_row[sx];
                dst_row[dx + 1] = src_row[sx + 1];
                dst_row[dx + 2] = src_row[sx + 2];
            }
        }
        ncnn::Mat flip_out;
        if (infer_once(flipped_in.data(), flip_out) && flip_out.w == out_w && flip_out.h == out_h &&
            flip_out.c >= 3 && base_out.c >= 3) {
            for (int c = 0; c < 3; ++c) {
                float* b_ptr = base_out.channel(c);
                const float* f_ptr = flip_out.channel(c);
                for (int y = 0; y < out_h; ++y) {
                    float* b_row = b_ptr + static_cast<size_t>(y) * out_w;
                    const float* f_row = f_ptr + static_cast<size_t>(y) * out_w;
                    for (int x = 0; x < out_w; ++x) {
                        b_row[x] = 0.5f * (b_row[x] + f_row[out_w - 1 - x]);
                    }
                }
            }
        }
    }

    base_out.substract_mean_normalize(nullptr, denorm_vals);
    out_rgb.resize(static_cast<size_t>(out_w) * out_h * 3);
    base_out.to_pixels(out_rgb.data(), ncnn::Mat::PIXEL_RGB);
    return true;
}

} // namespace

extern "C" {

JNIEXPORT jboolean JNICALL
Java_com_upscalepeak_app_core_NativeUpscaler_hasVulkanGpu(JNIEnv* /*env*/, jobject /*thiz*/) {
    ensure_gpu_instance();
    return (g_gpu_initialized && ncnn::get_gpu_count() > 0) ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jstring JNICALL
Java_com_upscalepeak_app_core_NativeUpscaler_getVulkanDeviceName(JNIEnv* env, jobject /*thiz*/) {
    ensure_gpu_instance();
    if (g_gpu_initialized && ncnn::get_gpu_count() > 0) {
        const int idx = ncnn::get_default_gpu_index();
        const char* name = ncnn::get_gpu_info(idx).device_name();
        if (name && name[0] != '\0') {
            return env->NewStringUTF(name);
        }
    }
    return env->NewStringUTF("CPU (OpenMP)");
}

JNIEXPORT void JNICALL
Java_com_upscalepeak_app_core_NativeUpscaler_cancelActiveJob(JNIEnv* /*env*/, jobject /*thiz*/) {
    g_cancel_requested.store(true, std::memory_order_seq_cst);
}

JNIEXPORT jobject JNICALL
Java_com_upscalepeak_app_core_NativeUpscaler_upscaleRgbaFile(
    JNIEnv* env,
    jobject /*thiz*/,
    jobject asset_manager_obj,
    jboolean use_asset_model,
    jstring j_param_path,
    jstring j_bin_path,
    jstring j_input_rgba_path,
    jint width,
    jint height,
    jstring j_output_rgba_path,
    jint model_scale,
    jint tile_size_arg,
    jint tile_pad_arg,
    jboolean use_vulkan_arg,
    jboolean tta_mode_arg,
    jobject listener) {
    g_cancel_requested.store(false, std::memory_order_seq_cst);

    if (width <= 0 || height <= 0 || model_scale <= 0) {
        return make_result(env, false, false, false, 0, 0, "Invalid dimensions or scale");
    }

    const char* c_param = env->GetStringUTFChars(j_param_path, nullptr);
    const char* c_bin = env->GetStringUTFChars(j_bin_path, nullptr);
    const char* c_in_path = env->GetStringUTFChars(j_input_rgba_path, nullptr);
    const char* c_out_path = env->GetStringUTFChars(j_output_rgba_path, nullptr);
    std::string param_path = c_param ? c_param : "";
    std::string bin_path = c_bin ? c_bin : "";
    std::string in_path = c_in_path ? c_in_path : "";
    std::string out_path = c_out_path ? c_out_path : "";
    if (c_param) env->ReleaseStringUTFChars(j_param_path, c_param);
    if (c_bin) env->ReleaseStringUTFChars(j_bin_path, c_bin);
    if (c_in_path) env->ReleaseStringUTFChars(j_input_rgba_path, c_in_path);
    if (c_out_path) env->ReleaseStringUTFChars(j_output_rgba_path, c_out_path);

    jmethodID on_progress = nullptr;
    if (listener) {
        jclass lcls = env->GetObjectClass(listener);
        on_progress = env->GetMethodID(lcls, "onProgress", "(F)V");
        env->DeleteLocalRef(lcls);
    }

    ensure_gpu_instance();
    bool use_vulkan = (use_vulkan_arg == JNI_TRUE) && g_gpu_initialized && ncnn::get_gpu_count() > 0;

    auto init_net = [&](ncnn::Net& net, bool vulkan_enabled) -> bool {
        net.clear();
        net.opt.use_vulkan_compute = vulkan_enabled;
        net.opt.use_fp16_packed = true;
        net.opt.use_fp16_storage = true;
        net.opt.use_fp16_arithmetic = false;
        net.opt.num_threads = std::max(1, ncnn::get_big_cpu_count());
        if (vulkan_enabled) {
            net.set_vulkan_device(ncnn::get_default_gpu_index());
        }

        if (use_asset_model == JNI_TRUE) {
            AAssetManager* mgr = AAssetManager_fromJava(env, asset_manager_obj);
            if (!mgr) return false;
            if (net.load_param(mgr, param_path.c_str()) != 0) return false;
            if (net.load_model(mgr, bin_path.c_str()) != 0) return false;
        } else {
            if (net.load_param(param_path.c_str()) != 0) return false;
            if (net.load_model(bin_path.c_str()) != 0) return false;
        }
        return !net.input_names().empty() && !net.output_names().empty();
    };

    ncnn::Net net;
    if (!init_net(net, use_vulkan)) {
        if (use_vulkan) {
            use_vulkan = false;
            if (!init_net(net, false)) {
                return make_result(env, false, false, false, 0, 0, "Failed to load NCNN model");
            }
        } else {
            return make_result(env, false, false, false, 0, 0, "Failed to load NCNN model");
        }
    }

    const size_t in_rgba_bytes = static_cast<size_t>(width) * height * 4;
    std::vector<uint8_t> in_rgba(in_rgba_bytes);
    {
        FILE* fin = std::fopen(in_path.c_str(), "rb");
        if (!fin) {
            return make_result(env, false, use_vulkan, false, 0, 0, "Failed to open input RGBA buffer");
        }
        const size_t read_n = std::fread(in_rgba.data(), 1, in_rgba_bytes, fin);
        std::fclose(fin);
        if (read_n != in_rgba_bytes) {
            return make_result(env, false, use_vulkan, false, 0, 0, "Incomplete input RGBA buffer");
        }
    }

    const int out_w = width * model_scale;
    const int out_h = height * model_scale;
    const size_t out_rgba_bytes = static_cast<size_t>(out_w) * out_h * 4;
    std::vector<uint8_t> out_rgba(out_rgba_bytes, 255);

    const int tile_size = std::clamp(static_cast<int>(tile_size_arg), 64, 512);
    const int tile_pad = (width <= tile_size && height <= tile_size)
                             ? 0
                             : std::clamp(static_cast<int>(tile_pad_arg), 0, 32);
    const int tiles_x = (width + tile_size - 1) / tile_size;
    const int tiles_y = (height + tile_size - 1) / tile_size;
    const int total_tiles = std::max(1, tiles_x * tiles_y);

    const char* in_blob = net.input_names()[0];
    const char* out_blob = net.output_names()[0];

    std::vector<uint8_t> tile_rgb;
    std::vector<uint8_t> tile_out_rgb;
    int done_tiles = 0;

    for (int ty = 0; ty < tiles_y; ++ty) {
        for (int tx = 0; tx < tiles_x; ++tx) {
            if (g_cancel_requested.load(std::memory_order_seq_cst)) {
                return make_result(env, false, use_vulkan, true, 0, 0, "Cancelled");
            }

            const int in_x0 = tx * tile_size;
            const int in_y0 = ty * tile_size;
            const int in_x1 = std::min(in_x0 + tile_size, static_cast<int>(width));
            const int in_y1 = std::min(in_y0 + tile_size, static_cast<int>(height));

            const int pad_x0 = std::max(0, in_x0 - tile_pad);
            const int pad_y0 = std::max(0, in_y0 - tile_pad);
            const int pad_x1 = std::min(static_cast<int>(width), in_x1 + tile_pad);
            const int pad_y1 = std::min(static_cast<int>(height), in_y1 + tile_pad);

            const int crop_w = pad_x1 - pad_x0;
            const int crop_h = pad_y1 - pad_y0;
            tile_rgb.resize(static_cast<size_t>(crop_w) * crop_h * 3);

            for (int y = 0; y < crop_h; ++y) {
                const uint8_t* src_row =
                    in_rgba.data() + (static_cast<size_t>(pad_y0 + y) * width + pad_x0) * 4;
                uint8_t* dst_row = tile_rgb.data() + static_cast<size_t>(y) * crop_w * 3;
                for (int x = 0; x < crop_w; ++x) {
                    dst_row[x * 3] = src_row[x * 4];
                    dst_row[x * 3 + 1] = src_row[x * 4 + 1];
                    dst_row[x * 3 + 2] = src_row[x * 4 + 2];
                }
            }

            int tile_out_w = 0;
            int tile_out_h = 0;
            bool ok = run_single_tile(
                net,
                in_blob,
                out_blob,
                tile_rgb.data(),
                crop_w,
                crop_h,
                tta_mode_arg == JNI_TRUE,
                model_scale,
                tile_out_rgb,
                tile_out_w,
                tile_out_h);

            if (!ok && use_vulkan) {
                __android_log_print(
                    ANDROID_LOG_WARN,
                    kLogTag,
                    "Vulkan tile inference failed; falling back to CPU OpenMP");
                use_vulkan = false;
                if (init_net(net, false)) {
                    in_blob = net.input_names()[0];
                    out_blob = net.output_names()[0];
                    ok = run_single_tile(
                        net,
                        in_blob,
                        out_blob,
                        tile_rgb.data(),
                        crop_w,
                        crop_h,
                        tta_mode_arg == JNI_TRUE,
                        model_scale,
                        tile_out_rgb,
                        tile_out_w,
                        tile_out_h);
                }
            }

            if (!ok) {
                return make_result(env, false, use_vulkan, false, 0, 0, "NCNN inference failed");
            }

            const int eff_scale_x = std::max(1, tile_out_w / crop_w);
            const int eff_scale_y = std::max(1, tile_out_h / crop_h);
            const int valid_w = (in_x1 - in_x0) * eff_scale_x;
            const int valid_h = (in_y1 - in_y0) * eff_scale_y;
            const int src_off_x = (in_x0 - pad_x0) * eff_scale_x;
            const int src_off_y = (in_y0 - pad_y0) * eff_scale_y;
            const int dst_off_x = in_x0 * eff_scale_x;
            const int dst_off_y = in_y0 * eff_scale_y;

            for (int y = 0; y < valid_h; ++y) {
                const int sy = src_off_y + y;
                const int dy = dst_off_y + y;
                if (sy >= tile_out_h || dy >= out_h) continue;
                const int copy_w = std::min({valid_w, tile_out_w - src_off_x, out_w - dst_off_x});
                if (copy_w <= 0) continue;

                const uint8_t* src_rgb_row =
                    tile_out_rgb.data() + (static_cast<size_t>(sy) * tile_out_w + src_off_x) * 3;
                uint8_t* dst_rgba_row =
                    out_rgba.data() + (static_cast<size_t>(dy) * out_w + dst_off_x) * 4;

                const int src_ay = std::min(static_cast<int>(height) - 1, dy / model_scale);
                const uint8_t* src_alpha_row =
                    in_rgba.data() + static_cast<size_t>(src_ay) * width * 4;

                for (int x = 0; x < copy_w; ++x) {
                    const int dx = dst_off_x + x;
                    const int src_ax = std::min(static_cast<int>(width) - 1, dx / model_scale);
                    dst_rgba_row[x * 4] = src_rgb_row[x * 3];
                    dst_rgba_row[x * 4 + 1] = src_rgb_row[x * 3 + 1];
                    dst_rgba_row[x * 4 + 2] = src_rgb_row[x * 3 + 2];
                    dst_rgba_row[x * 4 + 3] = src_alpha_row[src_ax * 4 + 3];
                }
            }

            ++done_tiles;
            report_progress(
                env,
                listener,
                on_progress,
                (static_cast<float>(done_tiles) / static_cast<float>(total_tiles)) * 100.0f);
        }
    }

    if (g_cancel_requested.load(std::memory_order_seq_cst)) {
        return make_result(env, false, use_vulkan, true, 0, 0, "Cancelled");
    }

    FILE* fout = std::fopen(out_path.c_str(), "wb");
    if (!fout) {
        return make_result(env, false, use_vulkan, false, 0, 0, "Failed to open output RGBA file");
    }
    const size_t wrote_n = std::fwrite(out_rgba.data(), 1, out_rgba_bytes, fout);
    std::fclose(fout);
    if (wrote_n != out_rgba_bytes) {
        return make_result(env, false, use_vulkan, false, 0, 0, "Failed to write full output buffer");
    }

    return make_result(env, true, use_vulkan, false, out_w, out_h, nullptr);
}

} // extern "C"
