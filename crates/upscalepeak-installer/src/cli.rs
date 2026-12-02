use std::path::{Path, PathBuf};

/// Environment variable allowing automated tests to isolate the HKCU uninstall registry key.
pub const TEST_UNINSTALL_REG_ENV: &str = "UPSCALEPEAK_TEST_UNINSTALL_REG";

/// Default per-user Windows Registry Uninstall subkey under `HKCU`.
pub const DEFAULT_UNINSTALL_REG_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UpscalePeak";

/// Parsed command-line options for `upscalepeak-installer` / `uninstall.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallerCli {
    pub silent: bool,
    pub uninstall: bool,
    pub no_shortcuts: bool,
    pub smoke_test: bool,
    pub install_dir: Option<PathBuf>,
    pub reg_subkey: String,
    pub pack_payload: Option<PackPayloadArgs>,
}

/// Arguments for `--pack-payload <staging_dir> <output_setup_exe>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackPayloadArgs {
    pub staging_dir: PathBuf,
    pub output_exe: PathBuf,
}

fn strip_wrapping_quotes(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

/// Parses installer flags from an argument slice (including argv[0]) and executable path.
pub fn parse_cli_from(
    args: &[String],
    current_exe: Option<&Path>,
    env_reg_override: Option<&str>,
) -> InstallerCli {
    let mut silent = false;
    let mut uninstall = current_exe
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .is_some_and(|stem| stem.eq_ignore_ascii_case("uninstall"));
    let mut no_shortcuts = false;
    let mut smoke_test = false;
    let mut install_dir: Option<PathBuf> = None;
    let mut reg_subkey: Option<String> = None;
    let mut pack_payload: Option<PackPayloadArgs> = None;

    let mut i = 1; // skip argv[0]
    while i < args.len() {
        let arg = &args[i];
        let upper = arg.to_ascii_uppercase();

        if upper == "/S" || upper == "--SILENT" {
            silent = true;
        } else if upper == "/UNINSTALL" || upper == "--UNINSTALL" {
            uninstall = true;
        } else if upper == "/NO-SHORTCUTS" || upper == "--NO-SHORTCUTS" {
            no_shortcuts = true;
        } else if upper == "--SMOKE-TEST" {
            smoke_test = true;
        } else if upper.starts_with("/D=") {
            let val = strip_wrapping_quotes(&arg[3..]);
            if !val.is_empty() {
                install_dir = Some(PathBuf::from(val));
            }
        } else if upper == "/D" {
            if let Some(next) = args.get(i + 1) {
                let val = strip_wrapping_quotes(next);
                if !val.is_empty() {
                    install_dir = Some(PathBuf::from(val));
                }
                i += 1;
            }
        } else if let Some(rest) = arg.strip_prefix("--reg-subkey=") {
            let val = strip_wrapping_quotes(rest);
            if !val.is_empty() {
                reg_subkey = Some(val.to_string());
            }
        } else if upper.starts_with("--REG-SUBKEY=") {
            let val = strip_wrapping_quotes(&arg["--reg-subkey=".len()..]);
            if !val.is_empty() {
                reg_subkey = Some(val.to_string());
            }
        } else if upper == "--REG-SUBKEY" || upper == "--REG-KEY" {
            if let Some(next) = args.get(i + 1) {
                let val = strip_wrapping_quotes(next);
                if !val.is_empty() {
                    reg_subkey = Some(val.to_string());
                }
                i += 1;
            }
        } else if upper.starts_with("--REG-KEY=") {
            let val = strip_wrapping_quotes(&arg["--reg-key=".len()..]);
            if !val.is_empty() {
                reg_subkey = Some(val.to_string());
            }
        } else if upper == "--PACK-PAYLOAD" {
            if let (Some(staging), Some(output)) = (args.get(i + 1), args.get(i + 2)) {
                pack_payload = Some(PackPayloadArgs {
                    staging_dir: PathBuf::from(strip_wrapping_quotes(staging)),
                    output_exe: PathBuf::from(strip_wrapping_quotes(output)),
                });
                i += 2;
            }
        }
        i += 1;
    }

    let resolved_reg_subkey = reg_subkey
        .or_else(|| {
            env_reg_override
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| DEFAULT_UNINSTALL_REG_SUBKEY.to_string());

    InstallerCli {
        silent,
        uninstall,
        no_shortcuts,
        smoke_test,
        install_dir,
        reg_subkey: resolved_reg_subkey,
        pack_payload,
    }
}

/// Parses CLI options from `std::env::args()` and `std::env::current_exe()`.
pub fn parse_cli() -> InstallerCli {
    let args: Vec<String> = std::env::args().collect();
    let exe = std::env::current_exe().ok();
    let env_reg = std::env::var(TEST_UNINSTALL_REG_ENV).ok();
    parse_cli_from(&args, exe.as_deref(), env_reg.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn test_parse_case_insensitive_silent_install_flags() {
        let cli = parse_cli_from(
            &s(&[
                "UpscalePeak-Setup.exe",
                "/s",
                "/no-shortcuts",
                "/d=C:\\Temp\\UpscalePeak App",
            ]),
            Some(Path::new(r"C:\Downloads\UpscalePeak-1.0.0-Setup-x64.exe")),
            Some(r"Software\UpscalePeakTest\Run1"),
        );

        assert!(cli.silent);
        assert!(!cli.uninstall);
        assert!(cli.no_shortcuts);
        assert!(!cli.smoke_test);
        assert_eq!(cli.install_dir, Some(PathBuf::from(r"C:\Temp\UpscalePeak App")));
        assert_eq!(cli.reg_subkey, r"Software\UpscalePeakTest\Run1");
    }

    #[test]
    fn test_parse_space_separated_d_and_reg_subkey_override() {
        let cli = parse_cli_from(
            &s(&[
                "setup.exe",
                "/D",
                r#""D:\Apps\UpscalePeak""#,
                "--reg-subkey=Software\\Custom\\Key",
                "/UNINSTALL",
            ]),
            Some(Path::new(r"C:\setup.exe")),
            Some(r"Software\IgnoredEnv"),
        );

        assert!(cli.uninstall);
        assert_eq!(cli.install_dir, Some(PathBuf::from(r"D:\Apps\UpscalePeak")));
        assert_eq!(cli.reg_subkey, r"Software\Custom\Key");
    }

    #[test]
    fn test_auto_uninstall_when_named_uninstall_exe() {
        let cli = parse_cli_from(
            &s(&["uninstall.exe", "/S"]),
            Some(Path::new(r"C:\Program Files\UpscalePeak\UnInstall.EXE")),
            None,
        );

        assert!(cli.uninstall);
        assert!(cli.silent);
        assert_eq!(cli.reg_subkey, DEFAULT_UNINSTALL_REG_SUBKEY);
    }

    #[test]
    fn test_parse_pack_payload_and_smoke_test() {
        let cli = parse_cli_from(
            &s(&[
                "upscalepeak-installer.exe",
                "--pack-payload",
                "target/staging",
                "dist/Setup.exe",
                "--smoke-test",
            ]),
            None,
            None,
        );

        assert!(cli.smoke_test);
        assert_eq!(
            cli.pack_payload,
            Some(PackPayloadArgs {
                staging_dir: PathBuf::from("target/staging"),
                output_exe: PathBuf::from("dist/Setup.exe"),
            })
        );
    }
}
