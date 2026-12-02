#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod payload;
mod ui;
mod win_integration;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use cli::{InstallerCli, parse_cli};
use payload::{
    ExtractProgress, copy_pe_stub_as_uninstaller, extract_payload_from_exe,
    pack_directory_to_setup_exe,
};
use win_integration::{
    create_shortcut, default_install_dir, desktop_shortcut_path, normalize_windows_path_for_compare,
    read_install_location_from_registry, remove_installed_files, remove_shortcuts,
    remove_uninstall_registry, schedule_self_delete, start_menu_shortcut_path,
    terminate_running_upscalepeak, write_uninstall_registry,
};

/// Configuration for executing an installation pass.
#[derive(Debug, Clone)]
pub struct InstallConfig {
    pub install_dir: PathBuf,
    pub create_desktop_shortcut: bool,
    pub create_start_menu_shortcut: bool,
    pub reg_subkey: String,
}

/// Result of a completed installation pass, including non-fatal shortcut warnings.
#[derive(Debug, Clone)]
pub struct InstallReport {
    pub install_dir: PathBuf,
    pub warnings: Vec<String>,
}

fn create_shortcut_with_retry(
    lnk_path: &Path,
    target_exe: &Path,
    working_dir: &Path,
    icon_path: &Path,
    description: &str,
) -> Result<()> {
    if let Err(first_err) = create_shortcut(lnk_path, target_exe, working_dir, icon_path, description) {
        std::thread::sleep(std::time::Duration::from_millis(150));
        create_shortcut(lnk_path, target_exe, working_dir, icon_path, description)
            .map_err(|_| first_err)
    } else {
        Ok(())
    }
}

/// Executes full installation: terminates running app, extracts payload, writes uninstaller stub,
/// creates requested `.lnk` shortcuts, and registers HKCU Uninstall metadata.
pub fn perform_install(
    cfg: &InstallConfig,
    progress_tx: Option<&flume::Sender<ExtractProgress>>,
) -> Result<InstallReport> {
    let current_exe = std::env::current_exe().context("failed to resolve installer exe path")?;

    terminate_running_upscalepeak(&cfg.install_dir);

    let stats = extract_payload_from_exe(&current_exe, &cfg.install_dir, progress_tx)?;
    let uninstaller_dest = cfg.install_dir.join("uninstall.exe");
    let uninstaller_bytes = copy_pe_stub_as_uninstaller(&current_exe, &uninstaller_dest)?;

    let target_exe = cfg.install_dir.join("upscalepeak.exe");
    let icon_path = {
        let staged_ico = cfg.install_dir.join("assets").join("icons").join("upscalepeak.ico");
        if staged_ico.is_file() {
            staged_ico
        } else {
            target_exe.clone()
        }
    };

    let mut warnings = Vec::new();

    if cfg.create_desktop_shortcut {
        if let Some(desktop_lnk) = desktop_shortcut_path() {
            if let Err(err) = create_shortcut_with_retry(
                &desktop_lnk,
                &target_exe,
                &cfg.install_dir,
                &icon_path,
                "UpscalePeak AI Image Upscaler",
            ) {
                warnings.push(format!(
                    "Desktop shortcut could not be created ({err:#}). You can still launch UpscalePeak from the install folder."
                ));
            }
        }
    }

    if cfg.create_start_menu_shortcut {
        if let Some(start_lnk) = start_menu_shortcut_path() {
            if let Err(err) = create_shortcut_with_retry(
                &start_lnk,
                &target_exe,
                &cfg.install_dir,
                &icon_path,
                "UpscalePeak AI Image Upscaler",
            ) {
                warnings.push(format!(
                    "Start Menu shortcut could not be created ({err:#})."
                ));
            }
        }
    }

    let total_kb = ((stats.bytes_written + uninstaller_bytes) / 1024).max(1) as u32;
    write_uninstall_registry(
        &cfg.reg_subkey,
        &cfg.install_dir,
        env!("CARGO_PKG_VERSION"),
        total_kb,
    )?;

    Ok(InstallReport {
        install_dir: cfg.install_dir.clone(),
        warnings,
    })
}

/// Executes uninstallation: terminates running app, removes files, shortcuts, and registry key.
///
/// When `schedule_delete_now` is true (silent uninstall), immediately schedules delayed self-delete
/// of `uninstall.exe` and `install_dir`. Otherwise returns `Some(install_dir)` so GUI mode can
/// schedule self-delete upon closing.
pub fn perform_uninstall(
    install_dir: &Path,
    reg_subkey: &str,
    schedule_delete_now: bool,
) -> Result<Option<PathBuf>> {
    terminate_running_upscalepeak(install_dir);
    remove_installed_files(install_dir)?;
    remove_shortcuts();
    remove_uninstall_registry(reg_subkey)?;

    let current_exe = std::env::current_exe().ok();
    let is_inside_install_dir = current_exe
        .as_ref()
        .is_some_and(|exe| is_exe_inside_install_dir(exe, install_dir));

    if let Some(exe) = current_exe.filter(|_| is_inside_install_dir) {
        if schedule_delete_now {
            schedule_self_delete(&exe, install_dir)?;
            return Ok(None);
        }
        return Ok(Some(install_dir.to_path_buf()));
    }

    Ok(None)
}

pub(crate) fn is_exe_inside_install_dir(exe: &Path, install_dir: &Path) -> bool {
    let Some(parent) = exe.parent() else {
        return false;
    };
    let parent_norm = normalize_windows_path_for_compare(parent);
    let dir_norm = normalize_windows_path_for_compare(install_dir);
    if !parent_norm.is_empty() && parent_norm == dir_norm {
        return true;
    }

    if let (Ok(canon_parent), Ok(canon_dir)) =
        (std::fs::canonicalize(parent), std::fs::canonicalize(install_dir))
    {
        let cp = normalize_windows_path_for_compare(&canon_parent);
        let cd = normalize_windows_path_for_compare(&canon_dir);
        return !cp.is_empty() && cp == cd;
    }

    false
}

pub(crate) fn resolve_uninstall_dir_with(
    cli: &InstallerCli,
    current_exe: Option<&Path>,
    reg_location: Option<PathBuf>,
    fallback_dir: PathBuf,
) -> PathBuf {
    if let Some(dir) = &cli.install_dir {
        return dir.clone();
    }
    if let Some(exe) = current_exe {
        if exe
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| stem.eq_ignore_ascii_case("uninstall"))
        {
            if let Some(parent) = exe.parent() {
                return parent.to_path_buf();
            }
        }
    }
    reg_location.unwrap_or(fallback_dir)
}

pub(crate) fn resolve_uninstall_dir(cli: &InstallerCli) -> PathBuf {
    resolve_uninstall_dir_with(
        cli,
        std::env::current_exe().ok().as_deref(),
        read_install_location_from_registry(&cli.reg_subkey),
        default_install_dir(),
    )
}

fn run_cli_mode(cli: &InstallerCli) -> Result<()> {
    if let Some(pack) = &cli.pack_payload {
        let base_exe = std::env::current_exe().context("failed to resolve upscalepeak-installer.exe")?;
        let stats = pack_directory_to_setup_exe(&base_exe, &pack.staging_dir, &pack.output_exe)?;
        println!(
            "Packed {} files ({} bytes PE + {} bytes tar.zst) -> {}",
            stats.files_packed,
            stats.base_pe_bytes,
            stats.payload_bytes,
            pack.output_exe.display()
        );
        return Ok(());
    }

    if cli.uninstall {
        let install_dir = resolve_uninstall_dir(cli);
        perform_uninstall(&install_dir, &cli.reg_subkey, true)?;
        return Ok(());
    }

    let cfg = InstallConfig {
        install_dir: cli.install_dir.clone().unwrap_or_else(default_install_dir),
        create_desktop_shortcut: !cli.no_shortcuts,
        create_start_menu_shortcut: !cli.no_shortcuts,
        reg_subkey: cli.reg_subkey.clone(),
    };
    let report = perform_install(&cfg, None)?;
    for warn in report.warnings {
        eprintln!("upscalepeak-installer warning: {warn}");
    }
    Ok(())
}

fn main() {
    let cli = parse_cli();

    if cli.pack_payload.is_some() || cli.silent {
        if let Err(err) = run_cli_mode(&cli) {
            eprintln!("upscalepeak-installer error: {err:#}");
            std::process::exit(1);
        }
        return;
    }

    ui::run_gui(cli);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cli::parse_cli_from;

    #[test]
    fn test_resolve_uninstall_dir_uses_registry_when_invoked_from_setup_exe() {
        let args = vec!["Setup.exe".to_string(), "/UNINSTALL".to_string()];
        let setup_exe = Path::new(r"C:\Users\Alice\Downloads\UpscalePeak-1.0.0-Setup-x64.exe");
        let cli = parse_cli_from(&args, Some(setup_exe), None);

        let resolved = resolve_uninstall_dir_with(
            &cli,
            Some(setup_exe),
            Some(PathBuf::from(r"D:\Apps\UpscalePeak")),
            PathBuf::from(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak"),
        );
        assert_eq!(resolved, PathBuf::from(r"D:\Apps\UpscalePeak"));
    }

    #[test]
    fn test_resolve_uninstall_dir_uses_parent_when_invoked_as_uninstall_exe() {
        let args = vec!["uninstall.exe".to_string()];
        let uninst_exe = Path::new(r"E:\Custom\UpscalePeak\uninstall.exe");
        let cli = parse_cli_from(&args, Some(uninst_exe), None);

        let resolved = resolve_uninstall_dir_with(
            &cli,
            Some(uninst_exe),
            Some(PathBuf::from(r"D:\Apps\UpscalePeak")),
            PathBuf::from(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak"),
        );
        assert_eq!(resolved, PathBuf::from(r"E:\Custom\UpscalePeak"));
    }

    #[test]
    fn test_is_exe_inside_install_dir_normalizes_trailing_slash_and_unc() {
        assert!(is_exe_inside_install_dir(
            Path::new(r"\\?\C:\Users\Alice\AppData\Local\Programs\UpscalePeak\uninstall.exe"),
            Path::new(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak\"),
        ));
        assert!(is_exe_inside_install_dir(
            Path::new(r"c:/users/alice/apps/upscalepeak/uninstall.exe"),
            Path::new(r"C:\Users\Alice\Apps\UpscalePeak"),
        ));
        assert!(!is_exe_inside_install_dir(
            Path::new(r"C:\Users\Alice\Downloads\UpscalePeak-Setup.exe"),
            Path::new(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak"),
        ));
    }
}
