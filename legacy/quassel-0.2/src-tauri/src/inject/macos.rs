use std::process::Command;

pub fn frontmost_pid() -> Option<i32> {
    let out = Command::new("osascript")
        .args([
            "-e",
            "tell application \"System Events\" to get unix id of first process whose frontmost is true",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .ok()
}

pub fn own_pid() -> i32 {
    std::process::id() as i32
}

pub fn focus_pid(pid: i32) {
    let script = format!(
        "tell application \"System Events\" to set frontmost of (first process whose unix id is {}) to true",
        pid
    );
    let _ = Command::new("osascript").args(["-e", &script]).output();
}
