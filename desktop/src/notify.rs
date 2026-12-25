//! Desktop notifications, with what each system has built in (Q168).

use std::thread;

/// Shows `text` under the title "hivetime"; a failure is ignored, a notice is never worth blocking for.
pub fn show(text: &str) {
    let text = text.to_string();
    // Its own thread, so the UI never waits and no child process is left unreaped.
    thread::spawn(move || platform::show(&text));
}

#[cfg(target_os = "linux")]
mod platform {
    pub fn show(text: &str) {
        let _ = std::process::Command::new("notify-send")
            .args(["hivetime", text])
            .status();
    }
}

#[cfg(target_os = "macos")]
mod platform {
    pub fn show(text: &str) {
        // The text goes in as an argument, so no quoting inside the script can break it.
        let _ = std::process::Command::new("osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "display notification (item 1 of argv) with title \"hivetime\"",
                "-e",
                "end run",
                text,
            ])
            .status();
    }
}

#[cfg(target_os = "windows")]
mod platform {
    pub fn show(text: &str) {
        let _ = notify_rust::Notification::new()
            .summary("hivetime")
            .body(text)
            .show();
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod platform {
    pub fn show(_text: &str) {}
}
