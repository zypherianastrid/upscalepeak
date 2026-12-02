from pathlib import Path
import zipfile

ROOT = Path(__file__).resolve().parents[2]
APK_PATH = ROOT / "dist" / "UpscalePeak-1.1.0-android-arm64.apk"
MANIFEST_PATH = ROOT / "android" / "app" / "src" / "main" / "AndroidManifest.xml"


def test_android_manifest_is_offline_and_hardened():
    manifest = MANIFEST_PATH.read_text(encoding="utf-8")
    assert "android.permission.INTERNET" not in manifest
    assert 'android:allowBackup="false"' in manifest
    assert 'android:usesCleartextTraffic="false"' in manifest


def test_android_release_apk_bundles_native_vulkan_and_all_six_models():
    assert APK_PATH.is_file(), f"Missing release APK: {APK_PATH}"
    with zipfile.ZipFile(APK_PATH, "r") as zf:
        names = set(zf.namelist())
    assert "lib/arm64-v8a/libupscalepeak_native.so" in names
    assert "lib/arm64-v8a/libc++_shared.so" in names

    expected_models = [
        "animesharp-4x",
        "ultramix-balanced-4x",
        "esrgan-animesharp-4x",
        "esrgan-ultramix-balanced-4x",
        "realesr-general-v3-4x",
        "realesr-general-wdn-v3-4x",
    ]
    for model in expected_models:
        assert f"assets/models/{model}.bin" in names
        assert f"assets/models/{model}.param" in names


def test_android_repository_does_not_throw_on_injustdecodebounds_null_return():
    repo_kt = (
        ROOT
        / "android"
        / "app"
        / "src"
        / "main"
        / "java"
        / "com"
        / "upscalepeak"
        / "app"
        / "data"
        / "UpscaleRepository.kt"
    ).read_text(encoding="utf-8")
    assert "ImageStreamHelper" in repo_kt
    assert "inJustDecodeBounds = true" in repo_kt
    # Regression guard: openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, boundsOpts) }
    # always evaluates to null when inJustDecodeBounds = true and falsely triggers ?: throw.
    assert 'BitmapFactory.decodeStream(it, null, boundsOpts)\n            } ?: throw' not in repo_kt
    assert 'BitmapFactory.decodeStream(it, null, boundsOpts)\n                } ?: throw' not in repo_kt

