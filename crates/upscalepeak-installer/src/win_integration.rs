use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{CloseHandle, HANDLE, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, ShellExecuteW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, Interface, PCWSTR, PWSTR};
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

/// Returns the default per-user installation directory (`%LOCALAPPDATA%\Programs\UpscalePeak`).
pub fn default_install_dir() -> PathBuf {
    if let Some(local_appdata) = known_folder_path(&FOLDERID_LocalAppData) {
        return local_appdata.join("Programs").join("UpscalePeak");
    }
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(local_appdata).join("Programs").join("UpscalePeak");
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Local")
            .join("Programs")
            .join("UpscalePeak");
    }
    PathBuf::from(r"C:\UpscalePeak")
}

/// Returns `%USERPROFILE%\Desktop\UpscalePeak.lnk` (via `FOLDERID_Desktop`).
pub fn desktop_shortcut_path() -> Option<PathBuf> {
    known_folder_path(&FOLDERID_Desktop)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .filter(|v| !v.is_empty())
                .map(|p| PathBuf::from(p).join("Desktop"))
        })
        .map(|dir| dir.join("UpscalePeak.lnk"))
}

/// Returns `%APPDATA%\Microsoft\Windows\Start Menu\Programs\UpscalePeak.lnk` (via `FOLDERID_Programs`).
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
        .map(|dir| dir.join("UpscalePeak.lnk"))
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

    let exe_path = install_dir.join("upscalepeak.exe");
    let uninstaller_path = install_dir.join("uninstall.exe");
    let install_str = install_dir.to_string_lossy().into_owned();
    let display_icon = format!("{},0", exe_path.display());
    let uninstall_cmd = format!("\"{}\"", uninstaller_path.display());
    let quiet_uninstall_cmd = format!("\"{}\" /S", uninstaller_path.display());

    key.set_value("DisplayName", &"UpscalePeak")?;
    key.set_value("DisplayVersion", &version)?;
    key.set_value("Publisher", &"UpscalePeak")?;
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

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub(crate) fn normalize_windows_path_for_compare(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    let stripped = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw
    };

    let (prefix, rest) = if let Some(after_unc) = stripped.strip_prefix(r"\\") {
        let mut parts = after_unc.splitn(3, '\\');
        match (parts.next(), parts.next()) {
            (Some(server), Some(share)) if !server.is_empty() && !share.is_empty() => (
                format!(r"\\{}\{}", server.to_ascii_lowercase(), share.to_ascii_lowercase()),
                parts.next().unwrap_or(""),
            ),
            _ => (String::from(r"\\"), after_unc),
        }
    } else if stripped.len() >= 2 && stripped.as_bytes()[1] == b':' {
        let drive = &stripped[..2];
        let tail = stripped[2..].trim_start_matches('\\');
        (drive.to_ascii_lowercase(), tail)
    } else {
        (String::new(), stripped.as_str())
    };

    let mut stack: Vec<String> = Vec::new();
    for seg in rest.split('\\') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            stack.pop();
        } else {
            stack.push(seg.to_ascii_lowercase());
        }
    }

    if prefix.is_empty() {
        stack.join(r"\")
    } else if stack.is_empty() {
        prefix
    } else {
        format!(r"{prefix}\{}", stack.join(r"\"))
    }
}

fn is_target_app_image(file_name: &str) -> bool {
    file_name.eq_ignore_ascii_case("upscalepeak.exe")
        || file_name.eq_ignore_ascii_case("upscalepeak-bin.exe")
}

/// Pure predicate checking whether a running process should be terminated for `install_dir`.
pub(crate) fn should_terminate_process(
    proc_exe: &Path,
    install_dir: &Path,
    proc_pid: u32,
    self_pid: u32,
) -> bool {
    if proc_pid == 0 || proc_pid == self_pid {
        return false;
    }

    let Some(file_name) = proc_exe.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if !is_target_app_image(file_name) {
        return false;
    }

    let proc_norm = normalize_windows_path_for_compare(proc_exe);
    let dir_norm = normalize_windows_path_for_compare(install_dir);
    if !dir_norm.is_empty() && proc_norm.starts_with(&format!(r"{dir_norm}\")) {
        return true;
    }

    if let Ok(canon_dir) = fs::canonicalize(install_dir) {
        let canon_norm = normalize_windows_path_for_compare(&canon_dir);
        if !canon_norm.is_empty() && proc_norm.starts_with(&format!(r"{canon_norm}\")) {
            return true;
        }
    }

    false
}

fn wide_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Terminates running `upscalepeak.exe` and `upscalepeak-bin.exe` processes located inside `install_dir`.
pub fn terminate_running_upscalepeak(install_dir: &Path) {
    let self_pid = std::process::id();
    let Ok(snapshot_handle) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return;
    };
    let snapshot = OwnedHandle(snapshot_handle);

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    if unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_err() {
        return;
    }

    loop {
        let pid = entry.th32ProcessID;
        let exe_name = wide_z_to_string(&entry.szExeFile);

        if pid != 0 && pid != self_pid && is_target_app_image(&exe_name) {
            if let Ok(proc_handle) = unsafe {
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid)
            } {
                let proc_guard = OwnedHandle(proc_handle);
                let mut path_buf = vec![0u16; 4096];
                let mut len = path_buf.len() as u32;
                let ok = unsafe {
                    QueryFullProcessImageNameW(
                        proc_guard.0,
                        PROCESS_NAME_WIN32,
                        PWSTR(path_buf.as_mut_ptr()),
                        &mut len,
                    )
                };
                if ok.is_ok() && len > 0 {
                    let proc_path = PathBuf::from(String::from_utf16_lossy(&path_buf[..len as usize]));
                    if should_terminate_process(&proc_path, install_dir, pid, self_pid) {
                        unsafe {
                            let _ = TerminateProcess(proc_guard.0, 1);
                            let _ = WaitForSingleObject(proc_guard.0, 2000);
                        }
                    }
                }
            }
        }

        if unsafe { Process32NextW(snapshot.0, &mut entry) }.is_err() {
            break;
        }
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
    let upscalepeak_exe = install_dir.join("upscalepeak.exe");
    if upscalepeak_exe.exists() {
        fs::remove_file(&upscalepeak_exe)
            .with_context(|| format!("failed to remove '{}'", upscalepeak_exe.display()))?;
    }
    if let Ok(entries) = fs::read_dir(install_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    let lower = name.to_ascii_lowercase();
                    if lower == "directml.dll" || lower.starts_with("onnxruntime") {
                        fs::remove_file(&p)
                            .with_context(|| format!("failed to remove '{}'", p.display()))?;
                    }
                }
            }
        }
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

/// Builds the `cmd.exe /C` retry script that waits, deletes `uninstall_exe`, and removes empty `install_dir`.
pub(crate) fn build_self_delete_script(uninstall_exe: &Path, install_dir: &Path) -> String {
    let exe_str = uninstall_exe.to_string_lossy();
    let dir_str = install_dir.to_string_lossy();
    format!(
        "for /l %i in (1,1,5) do @(if exist \"{exe_str}\" (ping -n 2 127.0.0.1 >nul & del /f /q \"{exe_str}\" >nul 2>&1) & if exist \"{dir_str}\" rmdir \"{dir_str}\" >nul 2>&1)"
    )
}

/// Spawns a hidden `cmd.exe` job that retries briefly, deletes `uninstall_exe`, and removes empty `install_dir`.
pub fn schedule_self_delete(uninstall_exe: &Path, install_dir: &Path) -> Result<()> {
    let script = build_self_delete_script(uninstall_exe, install_dir);

    Command::new("cmd.exe")
        .current_dir(std::env::temp_dir())
        .raw_arg(format!("/C \"{script}\""))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("failed to spawn delayed self-delete command")?;
    Ok(())
}

/// Sanitizes a user-supplied installation directory string by trimming whitespace,
/// stripping matching outer quotes, and removing redundant trailing separators (preserving drive roots).
pub fn sanitize_install_dir_input(raw: &str) -> PathBuf {
    let mut s = raw.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s = s[1..s.len() - 1].trim();
    }
    while s.ends_with(['\\', '/']) {
        let is_drive_root = s.len() == 3 && s.as_bytes()[1] == b':';
        if is_drive_root {
            break;
        }
        s = &s[..s.len() - 1];
    }
    PathBuf::from(s)
}

/// Relaunches the current installer elevated via UAC (`ShellExecuteW` `"runas"`).
pub fn relaunch_elevated(install_dir: &Path, no_shortcuts: bool) -> Result<()> {
    let exe = std::env::current_exe().context("failed to resolve installer exe path")?;
    let mut params = format!("/D=\"{}\"", install_dir.display());
    if no_shortcuts {
        params.push_str(" /NO-SHORTCUTS");
    }

    let verb_w = to_wide_null(OsStr::new("runas"));
    let exe_w = to_wide_null(exe.as_os_str());
    let params_w = to_wide_null(OsStr::new(&params));

    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(exe_w.as_ptr()),
            PCWSTR(params_w.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };

    if (result.0 as usize) <= 32 {
        anyhow::bail!(
            "Failed to request Administrator privileges (ShellExecuteW code {}).",
            result.0 as usize
        );
    }
    Ok(())
}

/// Launches the installed `upscalepeak.exe` cleanly.
pub fn launch_installed_app(install_dir: &Path) -> Result<()> {
    let exe = install_dir.join("upscalepeak.exe");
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
            "upscalepeak_win_integration_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let target_exe = root.join("upscalepeak.exe");
        let icon_path = root.join("upscalepeak.ico");
        let lnk_path = root.join("UpscalePeak.lnk");
        fs::write(&target_exe, b"MZ").unwrap();
        fs::write(&icon_path, b"").unwrap();

        create_shortcut(&lnk_path, &target_exe, &root, &icon_path, "UpscalePeak").unwrap();
        assert!(lnk_path.is_file());
        assert!(fs::metadata(&lnk_path).unwrap().len() > 64);

        let subkey = format!(r"Software\UpscalePeakUnitTest\{}", std::process::id());
        write_uninstall_registry(&subkey, &root, "1.0.0", 12345).unwrap();
        assert_eq!(read_install_location_from_registry(&subkey), Some(root.clone()));

        remove_uninstall_registry(&subkey).unwrap();
        assert_eq!(read_install_location_from_registry(&subkey), None);
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey(r"Software\UpscalePeakUnitTest");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_should_terminate_process_scoped_to_install_dir() {
        let install_dir = Path::new(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak\");
        let self_pid = 4242;

        // Matches target executables inside install_dir (case-insensitive, nested bin/)
        assert!(should_terminate_process(
            Path::new(r"c:\users\alice\appdata\local\programs\upscalepeak\upscalepeak.exe"),
            install_dir,
            1001,
            self_pid,
        ));
        assert!(should_terminate_process(
            Path::new(r"\\?\C:\Users\Alice\AppData\Local\Programs\UpscalePeak\bin\upscalepeak-bin.exe"),
            Path::new(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak"),
            1002,
            self_pid,
        ));

        // Rejects self PID
        assert!(!should_terminate_process(
            Path::new(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak\upscalepeak.exe"),
            install_dir,
            self_pid,
            self_pid,
        ));

        // Rejects sibling directory prefix collision & unrelated directories
        assert!(!should_terminate_process(
            Path::new(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak-Portable\upscalepeak.exe"),
            install_dir,
            1003,
            self_pid,
        ));
        assert!(!should_terminate_process(
            Path::new(r"D:\Dev\upscalepeak-main\target\debug\upscalepeak.exe"),
            install_dir,
            1004,
            self_pid,
        ));

        // Rejects unrelated executable names even inside install_dir
        assert!(!should_terminate_process(
            Path::new(r"C:\Users\Alice\AppData\Local\Programs\UpscalePeak\uninstall.exe"),
            install_dir,
            1005,
            self_pid,
        ));
    }

    #[test]
    fn test_build_self_delete_script_uses_retry_loop_and_cleans_file() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_self_delete_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("uninstall.exe");
        fs::write(&exe, b"stub").unwrap();

        let script = build_self_delete_script(&exe, &dir);
        assert!(
            script.contains("for /l %i in (1,1,5)"),
            "Expected 5-attempt cmd /C retry loop in script: {script}"
        );

        schedule_self_delete(&exe, &dir).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
        while std::time::Instant::now() < deadline {
            if !dir.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(!exe.exists(), "uninstall.exe still present after self-delete");
        assert!(!dir.exists(), "install dir still present after self-delete");
    }

    #[test]
    fn test_sanitize_install_dir_input_handles_quotes_spaces_and_roots() {
        assert_eq!(
            sanitize_install_dir_input(r#"  "C:\Program Files\UpscalePeak\"  "#),
            PathBuf::from(r"C:\Program Files\UpscalePeak")
        );
        assert_eq!(
            sanitize_install_dir_input(r"'D:\Apps\UpscalePeak///'"),
            PathBuf::from(r"D:\Apps\UpscalePeak")
        );
        assert_eq!(
            sanitize_install_dir_input(r"C:\"),
            PathBuf::from(r"C:\")
        );
    }
}
