//! 进程和日志属于本次应用会话。窗口隐藏、重新打开或前端重新订阅不会重启任务。
use serde::Serialize;

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RunningTask {
    pub id: String,
    pub name: String,
    pub stopping: bool,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub timestamp: u64,
    pub stream: &'static str,
    pub message: String,
}

#[derive(Debug)]
pub enum Change {
    Running,
    Logs(String),
    Finished {
        id: String,
        name: String,
        stopped: bool,
        code: Option<i32>,
        detail: String,
    },
}

#[cfg(unix)]
mod process;
#[cfg(unix)]
mod streams;
#[cfg(unix)]
pub use process::Runner;

/// 由系统终端接管的命令不加入后台任务，也不采集其输出。这里只等待 AppleScript 投递完成。
#[cfg(target_os = "macos")]
pub fn open_terminal(command: &str) -> Result<(), String> {
    let result = terminal_process(command)
        .output()
        .map_err(|e| e.to_string())?;
    if result.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&result.stderr);
    Err(if error.trim().is_empty() {
        format!("Terminal: {}", result.status)
    } else {
        error.trim().to_string()
    })
}

#[cfg(target_os = "macos")]
fn terminal_process(command: &str) -> std::process::Command {
    let mut script = std::process::Command::new("/usr/bin/osascript");
    // 命令始终作为一个独立参数传入，不拼到脚本里，保留引号、换行和前导减号。
    script.args([
        "-e",
        r#"on run argv
        tell application "Terminal"
            activate
            do script (item 1 of argv)
        end tell
    end run"#,
        "--",
        command,
    ]);
    script
}

#[cfg(not(target_os = "macos"))]
pub fn open_terminal(_: &str) -> Result<(), String> {
    Err("Terminal mode requires macOS.".into())
}

// 旧版仅面向 macOS；不将按 Unix shell 语法保存的命令交给其他解释器。
#[cfg(not(unix))]
#[derive(Clone)]
pub struct Runner;
#[cfg(not(unix))]
impl Runner {
    pub fn new(_: impl Fn(Change) + Send + Sync + 'static) -> Self {
        Self
    }
    pub fn start(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
        Err("Background commands require a Unix shell.".into())
    }
    pub fn stop(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn running(&self) -> Vec<RunningTask> {
        vec![]
    }
    pub fn logs(&self, _: &str) -> Vec<LogEntry> {
        vec![]
    }
    pub fn clear(&self, _: &str) {}
    pub fn shutdown(&self) {}
}

#[cfg(all(test, unix))]
mod tests;
