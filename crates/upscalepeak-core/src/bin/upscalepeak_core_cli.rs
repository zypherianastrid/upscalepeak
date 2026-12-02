//! Diagnostic CLI for verifying `upscalepeak-core` domain logic and runner from automated tests.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use upscalepeak_core::{
    BatchJobConfig, DoubleJobConfig, SaveFormat, SingleJobConfig, UpscaleEvent, UpscalePeakRunner,
    build_batch_args, build_batch_output_dir, build_double_pass1_args, build_double_pass2_args,
    build_output_file_path, build_single_args, check_key_parity, collect_system_info,
    infer_model_scale, resolve_runtime_paths, scan_custom_models,
};

#[derive(Serialize)]
struct DumpSingleBatchOutput {
    mode: &'static str,
    model_scale: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    out_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    out_dir: Option<String>,
    args: Vec<String>,
}

#[derive(Serialize)]
struct DumpDoubleOutput {
    mode: &'static str,
    model_scale: u8,
    out_file: String,
    pass1: Vec<String>,
    pass2: Vec<String>,
}

#[derive(Serialize)]
struct ScanModelsOutput {
    models: Vec<String>,
    count: usize,
}

struct ParsedJobFlags {
    mode: String,
    input: PathBuf,
    output_dir: PathBuf,
    model: String,
    scale: u8,
    format: SaveFormat,
    compression: u8,
    tile_size: u32,
    gpu_id: String,
    custom_width: Option<u32>,
    custom_models_dir: Option<PathBuf>,
    tta_mode: bool,
    overwrite: bool,
    copy_metadata: bool,
}

fn next_arg<'a>(args: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str> {
    *idx += 1;
    args.get(*idx)
        .map(String::as_str)
        .with_context(|| format!("Missing value for {flag}"))
}

fn parse_job_flags(args: &[String], command_flag: &str) -> Result<ParsedJobFlags> {
    let mut mode = String::from("single");
    let mut input: Option<PathBuf> = None;
    let mut output_dir: Option<PathBuf> = None;
    let mut model = String::from("animesharp-4x");
    let mut scale: u8 = 4;
    let mut format = SaveFormat::Png;
    let mut compression: u8 = 0;
    let mut tile_size: u32 = 0;
    let mut gpu_id = String::new();
    let mut custom_width: Option<u32> = None;
    let mut custom_models_dir: Option<PathBuf> = None;
    let mut tta_mode = false;
    let mut overwrite = false;
    let mut copy_metadata = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag if flag == command_flag => {}
            "--mode" => mode = next_arg(args, &mut i, "--mode")?.to_ascii_lowercase(),
            "--input" => input = Some(PathBuf::from(next_arg(args, &mut i, "--input")?)),
            "--output-dir" => {
                output_dir = Some(PathBuf::from(next_arg(args, &mut i, "--output-dir")?))
            }
            "--model" => model = next_arg(args, &mut i, "--model")?.to_string(),
            "--scale" => scale = next_arg(args, &mut i, "--scale")?.parse()?,
            "--format" => format = next_arg(args, &mut i, "--format")?.parse()?,
            "--compression" => compression = next_arg(args, &mut i, "--compression")?.parse()?,
            "--tile-size" => tile_size = next_arg(args, &mut i, "--tile-size")?.parse()?,
            "--gpu-id" => gpu_id = next_arg(args, &mut i, "--gpu-id")?.to_string(),
            "--custom-width" => {
                custom_width = Some(next_arg(args, &mut i, "--custom-width")?.parse()?)
            }
            "--models-dir" => {
                custom_models_dir = Some(PathBuf::from(next_arg(args, &mut i, "--models-dir")?))
            }
            "--tta" => tta_mode = true,
            "--overwrite" => overwrite = true,
            "--copy-metadata" => copy_metadata = true,
            other => bail!("Unknown option: {other}"),
        }
        i += 1;
    }

    let input = input.with_context(|| format!("--input is required with {command_flag}"))?;
    let output_dir =
        output_dir.with_context(|| format!("--output-dir is required with {command_flag}"))?;

    Ok(ParsedJobFlags {
        mode,
        input,
        output_dir,
        model,
        scale,
        format,
        compression,
        tile_size,
        gpu_id,
        custom_width,
        custom_models_dir,
        tta_mode,
        overwrite,
        copy_metadata,
    })
}

fn run_dump_args(args: &[String]) -> Result<()> {
    let parsed = parse_job_flags(args, "--dump-args")?;
    let models_dir = match parsed.custom_models_dir {
        Some(dir) => dir,
        None => resolve_runtime_paths()?.models_dir,
    };

    let model_scale = infer_model_scale(&parsed.model);
    match parsed.mode.as_str() {
        "single" => {
            let out_file = build_output_file_path(
                &parsed.input,
                &parsed.output_dir,
                &parsed.model,
                parsed.scale,
                parsed.custom_width,
                parsed.format,
            );
            let job = SingleJobConfig {
                image_path: parsed.input,
                output_dir: parsed.output_dir,
                model: parsed.model,
                scale: parsed.scale,
                gpu_id: parsed.gpu_id,
                format: parsed.format,
                custom_width: parsed.custom_width,
                tile_size: parsed.tile_size,
                compression: parsed.compression,
                tta_mode: parsed.tta_mode,
                overwrite: parsed.overwrite,
                copy_metadata: parsed.copy_metadata,
            };
            let built = build_single_args(&job, &models_dir, &out_file);
            let payload = DumpSingleBatchOutput {
                mode: "single",
                model_scale,
                out_file: Some(out_file.to_string_lossy().into_owned()),
                out_dir: None,
                args: built,
            };
            println!("{}", serde_json::to_string_pretty(&payload)?);
        }
        "double" => {
            let out_file = build_output_file_path(
                &parsed.input,
                &parsed.output_dir,
                &parsed.model,
                parsed.scale,
                parsed.custom_width,
                parsed.format,
            );
            let job = DoubleJobConfig {
                image_path: parsed.input,
                output_dir: parsed.output_dir,
                model: parsed.model,
                scale: parsed.scale,
                gpu_id: parsed.gpu_id,
                format: parsed.format,
                custom_width: parsed.custom_width,
                tile_size: parsed.tile_size,
                compression: parsed.compression,
                tta_mode: parsed.tta_mode,
                copy_metadata: parsed.copy_metadata,
            };
            let pass1 = build_double_pass1_args(&job, &models_dir, &out_file);
            let pass2 = build_double_pass2_args(&job, &models_dir, &out_file);
            let payload = DumpDoubleOutput {
                mode: "double",
                model_scale,
                out_file: out_file.to_string_lossy().into_owned(),
                pass1,
                pass2,
            };
            println!("{}", serde_json::to_string_pretty(&payload)?);
        }
        "batch" => {
            let out_dir = build_batch_output_dir(
                &parsed.output_dir,
                &parsed.model,
                parsed.scale,
                parsed.custom_width,
                parsed.format,
            );
            let job = BatchJobConfig {
                batch_folder_path: parsed.input,
                output_dir: parsed.output_dir,
                model: parsed.model,
                scale: parsed.scale,
                gpu_id: parsed.gpu_id,
                format: parsed.format,
                custom_width: parsed.custom_width,
                tile_size: parsed.tile_size,
                compression: parsed.compression,
                tta_mode: parsed.tta_mode,
                copy_metadata: parsed.copy_metadata,
            };
            let built = build_batch_args(&job, &models_dir, &out_dir);
            let payload = DumpSingleBatchOutput {
                mode: "batch",
                model_scale,
                out_file: None,
                out_dir: Some(out_dir.to_string_lossy().into_owned()),
                args: built,
            };
            println!("{}", serde_json::to_string_pretty(&payload)?);
        }
        other => bail!("Unsupported --mode '{other}', expected single|double|batch"),
    }

    Ok(())
}

fn resolve_paths_with_custom_models(
    custom_models_dir: Option<PathBuf>,
) -> Result<upscalepeak_core::RuntimePaths> {
    let mut paths = resolve_runtime_paths()?;
    if let Some(custom_dir) = custom_models_dir {
        paths.models_dir = custom_dir;
    }
    Ok(paths)
}

fn execute_and_stream_events(rx: flume::Receiver<UpscaleEvent>) -> Result<()> {
    let mut terminal_error: Option<String> = None;
    for event in rx {
        println!("{}", serde_json::to_string(&event)?);
        match event {
            UpscaleEvent::Error(msg) => terminal_error = Some(msg),
            UpscaleEvent::Cancelled => terminal_error = Some("Upscale cancelled".to_string()),
            _ => {}
        }
    }

    if let Some(err) = terminal_error {
        bail!("{err}");
    }
    Ok(())
}

fn run_single(args: &[String]) -> Result<()> {
    let parsed = parse_job_flags(args, "--run-single")?;
    let paths = resolve_paths_with_custom_models(parsed.custom_models_dir)?;

    let job = SingleJobConfig {
        image_path: parsed.input,
        output_dir: parsed.output_dir,
        model: parsed.model,
        scale: parsed.scale,
        gpu_id: parsed.gpu_id,
        format: parsed.format,
        custom_width: parsed.custom_width,
        tile_size: parsed.tile_size,
        compression: parsed.compression,
        tta_mode: parsed.tta_mode,
        overwrite: parsed.overwrite,
        copy_metadata: parsed.copy_metadata,
    };

    let runner = UpscalePeakRunner::new();
    let rx = runner.start_single(&paths, job)?;
    execute_and_stream_events(rx)
}

fn run_double(args: &[String]) -> Result<()> {
    let parsed = parse_job_flags(args, "--run-double")?;
    let paths = resolve_paths_with_custom_models(parsed.custom_models_dir)?;

    let job = DoubleJobConfig {
        image_path: parsed.input,
        output_dir: parsed.output_dir,
        model: parsed.model,
        scale: parsed.scale,
        gpu_id: parsed.gpu_id,
        format: parsed.format,
        custom_width: parsed.custom_width,
        tile_size: parsed.tile_size,
        compression: parsed.compression,
        tta_mode: parsed.tta_mode,
        copy_metadata: parsed.copy_metadata,
    };

    let runner = UpscalePeakRunner::new();
    let rx = runner.start_double(&paths, job)?;
    execute_and_stream_events(rx)
}

fn run_batch(args: &[String]) -> Result<()> {
    let parsed = parse_job_flags(args, "--run-batch")?;
    let paths = resolve_paths_with_custom_models(parsed.custom_models_dir)?;

    let job = BatchJobConfig {
        batch_folder_path: parsed.input,
        output_dir: parsed.output_dir,
        model: parsed.model,
        scale: parsed.scale,
        gpu_id: parsed.gpu_id,
        format: parsed.format,
        custom_width: parsed.custom_width,
        tile_size: parsed.tile_size,
        compression: parsed.compression,
        tta_mode: parsed.tta_mode,
        copy_metadata: parsed.copy_metadata,
    };

    let runner = UpscalePeakRunner::new();
    let rx = runner.start_batch(&paths, job)?;
    execute_and_stream_events(rx)
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "upscalepeak-core-cli\n\
             Options:\n  \
             --dump-args --mode <single|double|batch> --input <path> --output-dir <path> [options]\n  \
             --run-single --input <path> --output-dir <path> [options]\n  \
             --run-double --input <path> --output-dir <path> [options]\n  \
             --run-batch --input <dir> --output-dir <path> [options]\n  \
             --scan-models <dir>\n  \
             --check-i18n\n  \
             --sysinfo"
        );
        return Ok(());
    }

    if args.iter().any(|a| a == "--dump-args") {
        return run_dump_args(&args);
    }

    if args.iter().any(|a| a == "--run-single") {
        return run_single(&args);
    }

    if args.iter().any(|a| a == "--run-double") {
        return run_double(&args);
    }

    if args.iter().any(|a| a == "--run-batch") {
        return run_batch(&args);
    }

    if let Some(pos) = args.iter().position(|a| a == "--scan-models") {
        let dir = args
            .get(pos + 1)
            .context("Missing directory path after --scan-models")?;
        let models = scan_custom_models(std::path::Path::new(dir))?;
        let payload = ScanModelsOutput {
            count: models.len(),
            models,
        };
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    if args.iter().any(|a| a == "--check-i18n") {
        let report = check_key_parity();
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    if args.iter().any(|a| a == "--sysinfo") {
        let specs = collect_system_info();
        println!("{}", serde_json::to_string_pretty(&specs)?);
        return Ok(());
    }

    bail!("No recognized command flag provided; pass --help for usage")
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}
