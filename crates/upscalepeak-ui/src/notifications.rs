use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use gpui::{App, SystemNotification};

/// Returns `true` when system notifications are permitted by user settings.
pub fn should_send_system_notification(turn_off_notifications: bool) -> bool {
    !turn_off_notifications
}

/// Dispatches a non-blocking Windows toast notification through GPUI's native WinRT notifier.
pub fn send_system_notification(
    turn_off_notifications: bool,
    title: &str,
    body: &str,
    cx: &App,
) {
    if !should_send_system_notification(turn_off_notifications) {
        return;
    }
    cx.show_system_notification(SystemNotification {
        tag: "upscalepeak-status".into(),
        title: title.to_string().into(),
        body: body.to_string().into(),
        actions: Vec::new(),
    });
}

/// Opens a folder (or reveals a file) in Windows Explorer without blocking.
pub fn open_folder(path: &Path) -> Result<()> {
    if !path.exists() {
        bail!("Target folder or file does not exist: {}", path.display());
    }

    let mut cmd = Command::new("explorer.exe");
    if path.is_file() {
        cmd.arg(format!("/select,{}", path.display()));
    } else {
        cmd.arg(path);
    }

    cmd.spawn()
        .with_context(|| format!("Failed to open Explorer for {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_send_system_notification_respects_preference() {
        assert!(should_send_system_notification(false));
        assert!(!should_send_system_notification(true));
    }

    #[test]
    fn test_open_folder_rejects_missing_path() {
        let missing = std::env::temp_dir().join("upscalepeak_nonexistent_folder_123456");
        assert!(open_folder(&missing).is_err());
    }
}
