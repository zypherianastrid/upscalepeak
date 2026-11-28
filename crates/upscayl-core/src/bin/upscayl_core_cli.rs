//! Diagnostic CLI for verifying `upscayl-core` domain logic from automated tests.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use upscayl_core::{
    BatchJobConfig, DoubleJobConfig, SaveFormat, SingleJobConfig, build_batch_args,
    build_batch_output_dir, build_double_pass1_args, build_double_pass2_args,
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

fn next_arg<'a>(args: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str> {
    *idx += 1;
    args.get(*idx)
        .map(String::as_str)
        .with_context(|| format!("Missing value for {flag}"))
}

fn run_dump_args(args: &[String]) -> Result<()> {
    let mut mode = String::from("single");
    let mut input: Option<PathBuf> = None;
    let mut output_dir: Option<PathBuf> = None;
    let mut model = String::from("upscayl-standard-4x");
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
            "--dump-args" => {}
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

    let input = input.context("--input is required with --dump-args")?;
    let output_dir = output_dir.context("--output-dir is required with --dump-args")?;
    let models_dir = match custom_models_dir {
        Some(dir) => dir,
        None => resolve_runtime_paths()?.models_dir,
    };

    let model_scale = infer_model_scale(&model);
    match mode.as_str() {
        "single" => {
            let out_file =
                build_output_file_path(&input, &output_dir, &model, scale, custom_width, format);
            let job = SingleJobConfig {
                image_path: input,
                output_dir,
                model,
                scale,
                gpu_id,
                format,
                custom_width,
                tile_size,
                compression,
                tta_mode,
                overwrite,
                copy_metadata,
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
            let out_file =
                build_output_file_path(&input, &output_dir, &model, scale, custom_width, format);
            let job = DoubleJobConfig {
                image_path: input,
                output_dir,
                model,
                scale,
                gpu_id,
                format,
                custom_width,
                tile_size,
                compression,
                tta_mode,
                copy_metadata,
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
            let out_dir =
                build_batch_output_dir(&output_dir, &model, scale, custom_width, format);
            let job = BatchJobConfig {
                batch_folder_path: input,
                output_dir,
                model,
                scale,
                gpu_id,
                format,
                custom_width,
                tile_size,
                compression,
                tta_mode,
                copy_metadata,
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

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "upscayl-core-cli\n\
             Options:\n  \
             --dump-args --mode <single|double|batch> --input <path> --output-dir <path> [options]\n  \
             --scan-models <dir>\n  \
             --check-i18n\n  \
             --sysinfo"
        );
        return Ok(());
    }

    if args.iter().any(|a| a == "--dump-args") {
        return run_dump_args(&args);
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
