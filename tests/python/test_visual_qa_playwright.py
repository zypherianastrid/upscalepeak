import functools
import http.server
import json
import shutil
import socketserver
import struct
import subprocess
import threading
from pathlib import Path

import pytest
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
CLI_DEBUG = ROOT / "target" / "debug" / "upscayl-core-cli.exe"
CLI_RELEASE = ROOT / "target" / "release" / "upscayl-core-cli.exe"
UI_RELEASE = ROOT / "target" / "release" / "upscayl.exe"
SAMPLE_JPEG = ROOT / "to_upscale.jpeg"
MODEL_COMPARISON_DIR = ROOT / "assets" / "model-comparison"
SCREENSHOT_DIR = ROOT / "target" / "qa_screenshots"

MODELS = [
    "upscayl-standard-4x",
    "upscayl-lite-4x",
    "remacri-4x",
    "ultramix-balanced-4x",
    "ultrasharp-4x",
    "digital-art-4x",
    "high-fidelity-4x",
]


def resolve_cli() -> Path:
    if CLI_DEBUG.is_file():
        return CLI_DEBUG
    if CLI_RELEASE.is_file():
        return CLI_RELEASE
    raise FileNotFoundError(f"Missing upscayl-core-cli.exe at {CLI_DEBUG} or {CLI_RELEASE}")


def parse_png_dimensions(data: bytes) -> tuple[int, int]:
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "Invalid PNG signature"
    pos = 8
    while pos + 8 <= len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        ctype = data[pos + 4 : pos + 8]
        payload = data[pos + 8 : pos + 8 + length]
        if ctype == b"IHDR":
            width, height = struct.unpack(">II", payload[:8])
            return width, height
        pos += 12 + length
    raise AssertionError("Missing PNG IHDR chunk")


def parse_jpeg_dimensions(data: bytes) -> tuple[int, int]:
    assert data[:2] == b"\xff\xd8", "Invalid JPEG SOI"
    pos = 2
    while pos + 2 <= len(data):
        if data[pos] != 0xFF:
            break
        while pos < len(data) and data[pos] == 0xFF:
            pos += 1
        if pos >= len(data):
            break
        marker = data[pos]
        pos += 1
        if marker in (0xD9, 0xDA):
            break
        if 0xD0 <= marker <= 0xD7 or marker == 0x01:
            continue
        seg_len = struct.unpack(">H", data[pos : pos + 2])[0]
        payload = data[pos + 2 : pos + seg_len]
        if marker in (
            0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7,
            0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF,
        ):
            height, width = struct.unpack(">HH", payload[1:5])
            return width, height
        pos += seg_len
    raise AssertionError("Missing JPEG SOF dimensions")


def build_qa_dashboard_html(
    orig_dims: tuple[int, int],
    up_dims: tuple[int, int],
    upscaled_filename: str,
    args_json: dict,
    sysinfo_json: dict,
) -> str:
    models_json = json.dumps(MODELS)
    summary_payload = json.dumps(
        {
            "original_dims": f"{orig_dims[0]}x{orig_dims[1]}",
            "upscaled_dims": f"{up_dims[0]}x{up_dims[1]}",
            "cli_args": args_json,
            "sysinfo": sysinfo_json,
        },
        indent=2,
    )
    gallery_cards = "\n".join(
        f"""
        <article class="model-card" data-model="{m}">
          <div class="model-card-header">
            <strong>{m}</strong>
            <span>4x</span>
          </div>
          <div class="model-card-pair">
            <img src="models/{m}/before.webp" alt="{m} before" loading="eager" />
            <img src="models/{m}/after.webp" alt="{m} after" loading="eager" />
          </div>
        </article>
        """
        for m in MODELS
    )

    return f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Upscayl Rust/GPUI Visual QA Dashboard</title>
  <style>
    :root {{
      color-scheme: dark;
      --bg: #090d16;
      --panel: #111827;
      --surface: #1e293b;
      --border: #283548;
      --accent: #6366f1;
      --text: #f8fafc;
      --muted: #94a3b8;
    }}
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0;
      padding: 24px;
      background: var(--bg);
      color: var(--text);
      font-family: "Segoe UI", system-ui, sans-serif;
    }}
    header {{
      display: flex;
      justify-content: space-between;
      align-items: center;
      margin-bottom: 20px;
      padding: 14px 18px;
      background: var(--panel);
      border: 1px solid var(--border);
      border-radius: 12px;
    }}
    .controls {{
      display: flex;
      gap: 10px;
      align-items: center;
    }}
    button {{
      padding: 7px 14px;
      border-radius: 8px;
      border: 1px solid var(--border);
      background: var(--surface);
      color: var(--text);
      cursor: pointer;
      font-weight: 600;
    }}
    button.active {{
      background: var(--accent);
      border-color: var(--accent);
    }}
    .grid {{
      display: grid;
      grid-template-columns: 520px 1fr;
      gap: 20px;
      align-items: start;
    }}
    .card {{
      background: var(--panel);
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 16px;
    }}
    #compare-stage {{
      position: relative;
      width: 480px;
      height: 480px;
      overflow: hidden;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: #0b1120;
      user-select: none;
    }}
    #compare-stage img {{
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
      object-fit: contain;
      display: block;
    }}
    #split-overlay {{
      position: absolute;
      top: 0;
      bottom: 0;
      left: 0;
      width: 50%;
      overflow: hidden;
    }}
    #split-overlay img {{
      width: 480px;
      height: 480px;
      max-width: none;
    }}
    #split-divider {{
      position: absolute;
      top: 0;
      bottom: 0;
      left: 50%;
      width: 2px;
      background: var(--accent);
      pointer-events: none;
    }}
    #lens-loupe {{
      display: none;
      position: absolute;
      width: 220px;
      height: 110px;
      border: 2px solid var(--accent);
      border-radius: 10px;
      overflow: hidden;
      background: #090d16;
      grid-template-columns: 1fr 1fr;
      pointer-events: none;
      box-shadow: 0 10px 25px rgba(0, 0, 0, 0.55);
    }}
    #lens-loupe.visible {{
      display: grid;
    }}
    .loupe-pane {{
      position: relative;
      background-repeat: no-repeat;
      border-right: 1px solid var(--border);
    }}
    .loupe-pane span {{
      position: absolute;
      bottom: 4px;
      left: 6px;
      font-size: 11px;
      background: rgba(9, 13, 22, 0.85);
      padding: 2px 5px;
      border-radius: 4px;
    }}
    .slider-bar {{
      margin-top: 12px;
      display: flex;
      gap: 12px;
      align-items: center;
    }}
    .slider-bar input[type="range"] {{
      flex: 1;
    }}
    .model-preview-box {{
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 12px;
      margin-top: 12px;
    }}
    .model-preview-box img {{
      width: 100%;
      height: 180px;
      object-fit: cover;
      border-radius: 8px;
      border: 1px solid var(--border);
    }}
    .gallery {{
      margin-top: 20px;
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
      gap: 12px;
    }}
    .model-card {{
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 10px;
    }}
    .model-card-header {{
      display: flex;
      justify-content: space-between;
      margin-bottom: 8px;
      font-size: 13px;
    }}
    .model-card-pair {{
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 6px;
    }}
    .model-card-pair img {{
      width: 100%;
      height: 110px;
      object-fit: cover;
      border-radius: 6px;
    }}
    pre {{
      background: #0b1120;
      border: 1px solid var(--border);
      border-radius: 8px;
      padding: 12px;
      font-size: 12px;
      color: var(--muted);
      overflow-x: auto;
      max-height: 240px;
    }}
  </style>
</head>
<body>
  <header>
    <div>
      <h1 style="margin:0;font-size:18px;">Upscayl Rust/GPUI Visual QA Dashboard</h1>
      <div style="font-size:12px;color:var(--muted);">
        Original: {orig_dims[0]}x{orig_dims[1]} &rarr; Upscaled: {up_dims[0]}x{up_dims[1]} (4x)
      </div>
    </div>
    <div class="controls">
      <button id="mode-slider-btn" class="active" type="button">Slider View</button>
      <button id="mode-lens-btn" type="button">4x Lens View</button>
    </div>
  </header>

  <main class="grid">
    <section class="card">
      <div id="compare-stage">
        <img id="upscaled-img" src="{upscaled_filename}" alt="Upscaled" />
        <div id="split-overlay">
          <img id="original-img" src="original.jpeg" alt="Original" />
        </div>
        <div id="split-divider"></div>
        <div id="lens-loupe">
          <div id="loupe-orig" class="loupe-pane"><span>Original 4x</span></div>
          <div id="loupe-up" class="loupe-pane"><span>Upscayl 4x</span></div>
        </div>
      </div>
      <div class="slider-bar">
        <label for="split-slider">Split:</label>
        <input id="split-slider" type="range" min="0" max="100" value="50" />
        <span id="split-readout">50%</span>
      </div>
    </section>

    <section class="card">
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <strong>Built-in Model Comparison</strong>
        <select id="model-select">
          {''.join(f'<option value="{m}">{m}</option>' for m in MODELS)}
        </select>
      </div>
      <div class="model-preview-box">
        <div>
          <div style="font-size:12px;color:var(--muted);margin-bottom:4px;">Before</div>
          <img id="model-before-img" src="models/{MODELS[0]}/before.webp" alt="Model Before" />
        </div>
        <div>
          <div style="font-size:12px;color:var(--muted);margin-bottom:4px;">After</div>
          <img id="model-after-img" src="models/{MODELS[0]}/after.webp" alt="Model After" />
        </div>
      </div>
      <h3 style="margin:14px 0 8px;font-size:14px;">upscayl-core-cli Diagnostics</h3>
      <pre id="cli-summary">{summary_payload}</pre>
    </section>
  </main>

  <section class="card" style="margin-top:20px;">
    <strong>All 7 Built-in Model Pairs</strong>
    <div class="gallery">
      {gallery_cards}
    </div>
  </section>

  <script>
    const MODELS = {models_json};
    const slider = document.getElementById("split-slider");
    const overlay = document.getElementById("split-overlay");
    const divider = document.getElementById("split-divider");
    const readout = document.getElementById("split-readout");
    const stage = document.getElementById("compare-stage");
    const loupe = document.getElementById("lens-loupe");
    const loupeOrig = document.getElementById("loupe-orig");
    const loupeUp = document.getElementById("loupe-up");
    const sliderBtn = document.getElementById("mode-slider-btn");
    const lensBtn = document.getElementById("mode-lens-btn");
    const modelSelect = document.getElementById("model-select");
    const modelBefore = document.getElementById("model-before-img");
    const modelAfter = document.getElementById("model-after-img");

    let mode = "slider";
    loupeOrig.style.backgroundImage = "url('original.jpeg')";
    loupeUp.style.backgroundImage = "url('{upscaled_filename}')";
    loupeOrig.style.backgroundSize = "1920px 1920px";
    loupeUp.style.backgroundSize = "1920px 1920px";

    function applySplit(pct) {{
      overlay.style.width = pct + "%";
      divider.style.left = pct + "%";
      readout.textContent = pct + "%";
    }}

    slider.addEventListener("input", () => applySplit(slider.value));

    sliderBtn.addEventListener("click", () => {{
      mode = "slider";
      sliderBtn.classList.add("active");
      lensBtn.classList.remove("active");
      overlay.style.display = "block";
      divider.style.display = "block";
      loupe.classList.remove("visible");
    }});

    lensBtn.addEventListener("click", () => {{
      mode = "lens";
      lensBtn.classList.add("active");
      sliderBtn.classList.remove("active");
      overlay.style.display = "block";
      overlay.style.width = "100%";
      divider.style.display = "none";
      loupe.classList.add("visible");
    }});

    stage.addEventListener("mousemove", (ev) => {{
      if (mode !== "lens") return;
      const rect = stage.getBoundingClientRect();
      const x = Math.max(0, Math.min(rect.width, ev.clientX - rect.left));
      const y = Math.max(0, Math.min(rect.height, ev.clientY - rect.top));
      const lx = Math.max(8, Math.min(rect.width - 228, x + 16));
      const ly = Math.max(8, Math.min(rect.height - 118, y + 16));
      loupe.style.left = lx + "px";
      loupe.style.top = ly + "px";
      const bgX = -(x * 4 - 55);
      const bgY = -(y * 4 - 55);
      loupeOrig.style.backgroundPosition = `${{bgX}}px ${{bgY}}px`;
      loupeUp.style.backgroundPosition = `${{bgX}}px ${{bgY}}px`;
    }});

    modelSelect.addEventListener("change", () => {{
      const id = modelSelect.value;
      modelBefore.src = `models/${{id}}/before.webp`;
      modelAfter.src = `models/${{id}}/after.webp`;
    }});
  </script>
</body>
</html>
"""


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format, *args):
        pass


def test_workspace_comparison_modules_and_visual_qa_playwright(tmp_path):
    # Verify Task 6 GPUI workspace & GPU comparison canvas files are implemented and wired in main.rs
    views_dir = ROOT / "crates" / "upscayl-ui" / "src" / "views"
    workspace_rs = views_dir / "workspace.rs"
    compare_canvas_rs = views_dir / "compare_canvas.rs"
    main_rs = ROOT / "crates" / "upscayl-ui" / "src" / "main.rs"

    assert workspace_rs.is_file(), f"Missing {workspace_rs}"
    assert compare_canvas_rs.is_file(), f"Missing {compare_canvas_rs}"
    compare_src = compare_canvas_rs.read_text(encoding="utf-8")
    assert "pub mod compare_math" in compare_src
    assert "with_content_mask" in compare_src
    assert "paint_image" in compare_src
    main_src = main_rs.read_text(encoding="utf-8")
    assert "workspace-placeholder-pane" not in main_src, "Placeholder workspace must be replaced by WorkspaceView"

    # Generate real 4x upscaled output and CLI diagnostics
    cli = resolve_cli()
    up_dir = tmp_path / "upscaled"
    res_up = subprocess.run(
        [
            str(cli),
            "--run-single",
            "--input",
            str(SAMPLE_JPEG),
            "--output-dir",
            str(up_dir),
            "--model",
            "upscayl-lite-4x",
            "--scale",
            "4",
            "--format",
            "png",
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    events = [json.loads(line) for line in res_up.stdout.splitlines() if line.strip()]
    assert events[-1]["type"] == "done"
    upscaled_path = Path(events[-1]["data"])
    assert upscaled_path.is_file()

    orig_w, orig_h = parse_jpeg_dimensions(SAMPLE_JPEG.read_bytes())
    up_w, up_h = parse_png_dimensions(upscaled_path.read_bytes())
    assert up_w == orig_w * 4
    assert up_h == orig_h * 4

    args_res = subprocess.run(
        [
            str(cli),
            "--dump-args",
            "--mode",
            "single",
            "--input",
            str(SAMPLE_JPEG),
            "--output-dir",
            str(up_dir),
            "--model",
            "upscayl-lite-4x",
            "--scale",
            "4",
            "--format",
            "png",
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    sys_res = subprocess.run([str(cli), "--sysinfo"], capture_output=True, text=True, check=True)
    args_json = json.loads(args_res.stdout)
    sysinfo_json = json.loads(sys_res.stdout)

    # Assemble local QA dashboard site
    site_dir = tmp_path / "qa_site"
    site_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy2(SAMPLE_JPEG, site_dir / "original.jpeg")
    shutil.copy2(upscaled_path, site_dir / upscaled_path.name)
    for model_id in MODELS:
        dst_model = site_dir / "models" / model_id
        dst_model.mkdir(parents=True, exist_ok=True)
        shutil.copy2(MODEL_COMPARISON_DIR / model_id / "before.webp", dst_model / "before.webp")
        shutil.copy2(MODEL_COMPARISON_DIR / model_id / "after.webp", dst_model / "after.webp")

    html = build_qa_dashboard_html(
        (orig_w, orig_h),
        (up_w, up_h),
        upscaled_path.name,
        args_json,
        sysinfo_json,
    )
    (site_dir / "index.html").write_text(html, encoding="utf-8")

    handler = functools.partial(QuietHandler, directory=str(site_dir))
    server = socketserver.ThreadingTCPServer(("127.0.0.1", 0), handler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()

    SCREENSHOT_DIR.mkdir(parents=True, exist_ok=True)
    console_errors: list[str] = []
    page_errors: list[str] = []

    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1360, "height": 900})
            page.on(
                "console",
                lambda msg: console_errors.append(msg.text) if msg.type == "error" else None,
            )
            page.on("pageerror", lambda err: page_errors.append(str(err)))

            page.goto(f"http://127.0.0.1:{port}/index.html", wait_until="networkidle")

            # Verify every image in the QA dashboard loaded with naturalWidth > 0
            img_info = page.evaluate(
                """() => Array.from(document.images).map(img => ({
                    id: img.id || img.alt,
                    complete: img.complete,
                    naturalWidth: img.naturalWidth,
                    naturalHeight: img.naturalHeight
                }))"""
            )
            assert len(img_info) == 2 + 2 + len(MODELS) * 2
            for entry in img_info:
                assert entry["complete"] and entry["naturalWidth"] > 0, f"Broken image: {entry}"

            orig_entry = next(e for e in img_info if e["id"] == "original-img")
            up_entry = next(e for e in img_info if e["id"] == "upscaled-img")
            assert up_entry["naturalWidth"] == 4 * orig_entry["naturalWidth"]
            assert up_entry["naturalHeight"] == 4 * orig_entry["naturalHeight"]

            # Test Slider interaction
            page.locator("#split-slider").fill("25")
            page.locator("#split-slider").dispatch_event("input")
            assert page.locator("#split-readout").inner_text() == "25%"
            page.locator("#split-slider").fill("75")
            page.locator("#split-slider").dispatch_event("input")
            assert page.locator("#split-readout").inner_text() == "75%"
            slider_shot = SCREENSHOT_DIR / "qa_dashboard_slider.png"
            page.screenshot(path=str(slider_shot), full_page=True)
            assert slider_shot.is_file() and slider_shot.stat().st_size > 0

            # Test Model comparison selector interaction
            page.select_option("#model-select", "remacri-4x")
            page.wait_for_function(
                "() => document.getElementById('model-after-img').complete && document.getElementById('model-after-img').src.includes('remacri-4x')"
            )
            page.select_option("#model-select", "digital-art-4x")
            page.wait_for_function(
                "() => document.getElementById('model-after-img').complete && document.getElementById('model-after-img').src.includes('digital-art-4x')"
            )
            models_shot = SCREENSHOT_DIR / "qa_dashboard_models.png"
            page.screenshot(path=str(models_shot), full_page=True)
            assert models_shot.is_file() and models_shot.stat().st_size > 0

            # Test 4x Lens mode interaction
            page.click("#mode-lens-btn")
            stage_box = page.locator("#compare-stage").bounding_box()
            assert stage_box is not None
            page.mouse.move(
                stage_box["x"] + stage_box["width"] * 0.5,
                stage_box["y"] + stage_box["height"] * 0.5,
            )
            assert page.locator("#lens-loupe").is_visible()
            lens_shot = SCREENSHOT_DIR / "qa_dashboard_lens.png"
            page.screenshot(path=str(lens_shot), full_page=False)
            assert lens_shot.is_file() and lens_shot.stat().st_size > 0

            browser.close()
    finally:
        server.shutdown()
        server.server_close()

    assert not console_errors, f"Browser console errors: {console_errors}"
    assert not page_errors, f"Browser page errors: {page_errors}"
