use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, ShellLink,
};
use windows::core::{GUID, Interface, PCWSTR};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn known_folder_path(folder_id: &GUID) -> Option<PathBuf> {
    unsafe {
        let pwstr = SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None).ok()?;
        let result = pwstr.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(pwstr.0.cast()));
        result
    }
}

/// Returns the default per-user installation directory (`%LOCALAPPDATA%\Programs\Upscayl`).
pub fn default_install_dir() -> PathBuf {
    if let Some(local_appdata) = known_folder_path(&FOLDERID_LocalAppData) {
        return local_appdata.join("Programs").join("Upscayl");
    }
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(local_appdata).join("Programs").join("Upscayl");
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Local")
            .join("Programs")
            .join("Upscayl");
    }
    PathBuf::from(r"C:\Upscayl")
}

/// Returns `%USERPROFILE%\Desktop\Upscayl.lnk` (via `FOLDERID_Desktop`).
pub fn desktop_shortcut_path() -> Option<PathBuf> {
    known_folder_path(&FOLDERID_Desktop)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .filter(|v| !v.is_empty())
                .map(|p| PathBuf::from(p).join("Desktop"))
        })
        .map(|dir| dir.join("Upscayl.lnk"))
}

/// Returns `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Upscayl.lnk` (via `FOLDERID_Programs`).
pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    known_folder_path(&FOLDERID_Programs)
        .or_else(|| {
            std::env::var_os("APPDATA")
                .filter(|v| !v.is_empty())
                .map(|p| {
                    PathBuf::from(p)
                        .join("Microsoft")
                        .join("Windows")
                        .join("Start Menu")
                        .join("Programs")
                })
        })
        .map(|dir| dir.join("Upscayl.lnk"))
}

struct ComApartmentGuard {
    should_uninit: bool,
}

impl ComApartmentGuard {
    fn init() -> Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_ok() {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            hr.ok().context("CoInitializeEx failed")?;
            unreachable!()
        }
    }
}

impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

/// Creates a Windows `.lnk` shell shortcut using `IShellLinkW` and `IPersistFile`.
pub fn create_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    working_dir: &Path,
    icon_path: &Path,
    description: &str,
) -> Result<()> {
    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create shortcut folder '{}'", parent.display()))?;
    }

    let _com = ComApartmentGuard::init()?;

    let target_w = to_wide_null(target_exe.as_os_str());
    let work_w = to_wide_null(working_dir.as_os_str());
    let icon_w = to_wide_null(icon_path.as_os_str());
    let desc_w = to_wide_null(OsStr::new(description));
    let lnk_w = to_wide_null(lnk_path.as_os_str());

    unsafe {
        let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .context("failed to instantiate ShellLink COM object")?;
        shell_link
            .SetPath(PCWSTR(target_w.as_ptr()))
            .context("IShellLinkW::SetPath failed")?;
        shell_link
            .SetWorkingDirectory(PCWSTR(work_w.as_ptr()))
            .context("IShellLinkW::SetWorkingDirectory failed")?;
        shell_link
            .SetIconLocation(PCWSTR(icon_w.as_ptr()), 0)
            .context("IShellLinkW::SetIconLocation failed")?;
        shell_link
            .SetDescription(PCWSTR(desc_w.as_ptr()))
            .context("IShellLinkW::SetDescription failed")?;

        let persist: IPersistFile = shell_link
            .cast()
            .context("failed to query IPersistFile from ShellLink")?;
        persist
            .Save(PCWSTR(lnk_w.as_ptr()), true)
            .with_context(|| format!("IPersistFile::Save failed for '{}'", lnk_path.display()))?;
    }

    Ok(())
}

/// Writes per-user Uninstall metadata to `HKCU\<reg_subkey>`.
pub fn write_uninstall_registry(
    reg_subkey: &str,
    install_dir: &Path,
    version: &str,
    estimated_size_kb: u32,
) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(reg_subkey)
        .with_context(|| format!("failed to create HKCU\\{reg_subkey}"))?;

    let exe_path = install_dir.join("upscayl.exe");
    let uninstaller_path = install_dir.join("uninstall.exe");
    let install_str = install_dir.to_string_lossy().into_owned();
    let display_icon = format!("{},0", exe_path.display());
    let uninstall_cmd = format!("\"{}\"", uninstaller_path.display());
    let quiet_uninstall_cmd = format!("\"{}\" /S", uninstaller_path.display());

    key.set_value("DisplayName", &"Upscayl")?;
    key.set_value("DisplayVersion", &version)?;
    key.set_value("Publisher", &"Upscayl")?;
    key.set_value("InstallLocation", &install_str)?;
    key.set_value("DisplayIcon", &display_icon)?;
    key.set_value("UninstallString", &uninstall_cmd)?;
    key.set_value("QuietUninstallString", &quiet_uninstall_cmd)?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    key.set_value("EstimatedSize", &estimated_size_kb.max(1))?;

    Ok(())
}

/// Removes `HKCU\<reg_subkey>`, ignoring `NotFound`.
pub fn remove_uninstall_registry(reg_subkey: &str) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    match hkcu.delete_subkey_all(reg_subkey) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err).with_context(|| format!("failed to delete HKCU\\{reg_subkey}")),
    }
}

/// Reads `InstallLocation` from `HKCU\<reg_subkey>` when present.
pub fn read_install_location_from_registry(reg_subkey: &str) -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey(reg_subkey).ok()?;
    let loc: String = key.get_value("InstallLocation").ok()?;
    let trimmed = loc.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

/// Terminates running `upscayl.exe` and `upscayl-bin.exe` processes before install/uninstall.
pub fn terminate_running_upscayl() {
    for image_name in ["upscayl.exe", "upscayl-bin.exe"] {
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", image_name])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
}

/// Removes Desktop and Start Menu shortcuts created by the installer.
pub fn remove_shortcuts() {
    if let Some(path) = desktop_shortcut_path() {
        let _ = fs::remove_file(path);
    }
    if let Some(path) = start_menu_shortcut_path() {
        let _ = fs::remove_file(path);
    }
}

/// Removes installed application binaries, models, and assets (leaving `uninstall.exe` for self-delete).
pub fn remove_installed_files(install_dir: &Path) -> Result<()> {
    let upscayl_exe = install_dir.join("upscayl.exe");
    if upscayl_exe.exists() {
        fs::remove_file(&upscayl_exe)
            .with_context(|| format!("failed to remove '{}'", upscayl_exe.display()))?;
    }
    for subdir in ["bin", "models", "assets"] {
        let dir = install_dir.join(subdir);
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .with_context(|| format!("failed to remove '{}'", dir.display()))?;
        }
    }
    Ok(())
}

/// Spawns a hidden `cmd.exe` job that waits briefly, deletes `uninstall_exe`, and removes empty `install_dir`.
pub fn schedule_self_delete(uninstall_exe: &Path, install_dir: &Path) -> Result<()> {
    let exe_str = uninstall_exe.to_string_lossy();
    let dir_str = install_dir.to_string_lossy();
    let script = format!(
        "ping -n 2 127.0.0.1 >nul & del /f /q \"{exe_str}\" >nul 2>&1 & rmdir \"{dir_str}\" >nul 2>&1"
    );

    Command::new("cmd.exe")
        .current_dir(std::env::temp_dir())
        .raw_arg(format!("/C \"{script}\""))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("failed to spawn delayed self-delete command")?;
    Ok(())
}

/// Launches the installed `upscayl.exe` cleanly.
pub fn launch_installed_app(install_dir: &Path) -> Result<()> {
    let exe = install_dir.join("upscayl.exe");
    Command::new(&exe)
        .current_dir(install_dir)
        .spawn()
        .with_context(|| format!("failed to launch '{}'", exe.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_shortcut_and_registry_isolation_round_trip() {
        let root = std::env::temp_dir().join(format!(
            "upscayl_win_integration_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let target_exe = root.join("upscayl.exe");
        let icon_path = root.join("upscayl.ico");
        let lnk_path = root.join("Upscayl.lnk");
        fs::write(&target_exe, b"MZ").unwrap();
        fs::write(&icon_path, b"").unwrap();

        create_shortcut(&lnk_path, &target_exe, &root, &icon_path, "Upscayl").unwrap();
        assert!(lnk_path.is_file());
        assert!(fs::metadata(&lnk_path).unwrap().len() > 64);

        let subkey = format!(r"Software\UpscaylUnitTest\{}", std::process::id());
        write_uninstall_registry(&subkey, &root, "2.15.0", 12345).unwrap();
        assert_eq!(read_install_location_from_registry(&subkey), Some(root.clone()));

        remove_uninstall_registry(&subkey).unwrap();
        assert_eq!(read_install_location_from_registry(&subkey), None);
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey(r"Software\UpscaylUnitTest");

        let _ = fs::remove_dir_all(&root);
    }
}
