use super::{Change, LogEntry, RunningTask, streams::Output};
use std::{
    collections::{HashMap, VecDeque},
    io,
    os::unix::process::CommandExt,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{Arc, Mutex, Once},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const STOP_GRACE: Duration = Duration::from_millis(600);

#[derive(Clone)]
pub struct Runner {
    session: Arc<Mutex<Session>>,
    notify: Arc<dyn Fn(Change) + Send + Sync>,
    shutdown: Arc<Once>,
}

#[derive(Default)]
struct Session {
    tasks: HashMap<String, Task>,
    logs: HashMap<String, History>,
    closed: bool,
}

struct Task {
    info: RunningTask,
    started_at: Instant,
    // 进程退出后先清除此句柄，再读完最后一批输出，最后释放配置 ID。
    child: Option<Child>,
    stop_deadline: Option<Instant>,
}

#[derive(Default)]
struct History {
    entries: VecDeque<LogEntry>,
    bytes: usize,
}

impl History {
    fn push(&mut self, stream: &'static str, message: String) {
        self.bytes += message.len();
        self.entries.push_back(LogEntry {
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            stream,
            message,
        });
        // 同时限制条数和字节数，避免长时间运行的服务或单条大块输出耗尽内存。
        while self.entries.len() > 1000 || self.bytes > 1024 * 1024 {
            self.bytes -= self.entries.pop_front().unwrap().message.len();
        }
    }
}

impl Runner {
    pub fn new(notify: impl Fn(Change) + Send + Sync + 'static) -> Self {
        Self {
            session: Arc::default(),
            notify: Arc::new(notify),
            shutdown: Arc::new(Once::new()),
        }
    }

    pub fn running(&self) -> Vec<RunningTask> {
        // 原版菜单按启动顺序列出任务，避免新增或停止任务时其他菜单项跳位。
        let session = self.session.lock().unwrap();
        let mut tasks = session.tasks.values().collect::<Vec<_>>();
        tasks.sort_by_key(|task| task.started_at);
        tasks.into_iter().map(|task| task.info.clone()).collect()
    }

    pub fn logs(&self, id: &str) -> Vec<LogEntry> {
        self.session
            .lock()
            .unwrap()
            .logs
            .get(id)
            .map(|history| history.entries.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self, id: &str) {
        self.session.lock().unwrap().logs.remove(id);
        self.emit(Change::Logs(id.into()));
    }

    pub fn start(&self, id: &str, name: &str, command: &str) -> Result<(), String> {
        let mut session = self.session.lock().unwrap();
        if session.closed {
            return Err("Shuttle is shutting down.".into());
        }
        if session.tasks.contains_key(id) {
            return Err("This command is already running.".into());
        }
        let shell = if cfg!(target_os = "macos") {
            "/bin/zsh"
        } else {
            "/bin/sh"
        };
        // 创建独立进程组，让管道中的子命令跟随停止，同时不影响 Shuttle 自身。
        let mut child = Command::new(shell)
            .args(["-lc", command])
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let output = Output::new(child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let info = RunningTask {
            id: id.into(),
            name: name.into(),
            stopping: false,
        };
        session.tasks.insert(
            id.into(),
            Task {
                info,
                started_at: Instant::now(),
                child: Some(child),
                stop_deadline: None,
            },
        );
        let runner = self.clone();
        let task_id = id.to_owned();
        if let Err(error) = thread::Builder::new().spawn(move || runner.monitor(&task_id, output)) {
            let mut task = session.tasks.remove(id).unwrap();
            task.terminate();
            return Err(error.to_string());
        }
        session
            .logs
            .entry(id.into())
            .or_default()
            .push("system", format!("Started: {command}"));
        drop(session);
        // 通知的接收方可以同步查询运行列表或日志，不能在持有会话锁时调用。
        self.emit(Change::Running);
        self.emit(Change::Logs(id.into()));
        Ok(())
    }

    pub fn stop(&self, id: &str) -> Result<(), String> {
        let mut session = self.session.lock().unwrap();
        let Some(task) = session.tasks.get_mut(id) else {
            return Ok(());
        };
        if !task.request_stop().map_err(|error| error.to_string())? {
            return Ok(());
        }
        session
            .logs
            .entry(id.into())
            .or_default()
            .push("system", "Stopping...".into());
        drop(session);
        self.emit(Change::Running);
        self.emit(Change::Logs(id.into()));
        Ok(())
    }

    /// 真正退出时收回所有后台进程。普通关窗只隐藏窗口，不会调用这里。
    pub fn shutdown(&self) {
        // 重复的退出请求共享一次收尾，不会让后到的请求提前结束进程。
        self.shutdown.call_once(|| self.finish_shutdown());
    }

    fn finish_shutdown(&self) {
        let mut session = self.session.lock().unwrap();
        session.closed = true;
        if session.tasks.is_empty() {
            return;
        }
        // 服务可能需要刷盘，先同时发送 TERM。只等待一次宽限期，期间监控线程继续排空管道。
        for task in session.tasks.values_mut() {
            let _ = task.request_stop();
        }
        drop(session);
        thread::sleep(STOP_GRACE);
        let mut session = self.session.lock().unwrap();
        let tasks = std::mem::take(&mut session.tasks);
        drop(session);
        for mut task in tasks.into_values() {
            task.terminate();
        }
    }

    fn emit(&self, change: Change) {
        // 退出宽限期仍要消费管道，避免子进程阻塞，但不再向正在关闭的窗口派发事件。
        let closed = self.session.lock().unwrap().closed;
        if !closed {
            (self.notify)(change);
        }
    }

    fn monitor(&self, id: &str, mut output: Output) {
        let mut updated = false;
        let mut last_notice = Instant::now();
        loop {
            let status = {
                let mut session = self.session.lock().unwrap();
                let Some(task) = session.tasks.get_mut(id) else {
                    return;
                };
                task.poll()
            };
            // 先确认进程状态再读取管道，退出时也能取到最后的 stdout 和 stderr。
            output.read(status.is_some(), |stream, message| {
                self.session
                    .lock()
                    .unwrap()
                    .logs
                    .entry(id.into())
                    .or_default()
                    .push(stream, message);
                updated = true;
            });
            if let Some(result) = status {
                let mut session = self.session.lock().unwrap();
                let Some(task) = session.tasks.remove(id) else {
                    return;
                };
                let code = result.as_ref().ok().and_then(ExitStatus::code);
                let stopped = task.info.stopping;
                let message = match &result {
                    _ if stopped => "Stopped".into(),
                    Ok(status) if status.success() => "Completed".into(),
                    Ok(status) => format!("Failed ({status})"),
                    Err(e) => format!("Failed: {e}"),
                };
                session
                    .logs
                    .entry(id.into())
                    .or_default()
                    .push("system", message);
                drop(session);
                self.emit(Change::Logs(id.into()));
                self.emit(Change::Running);
                self.emit(Change::Finished {
                    id: id.into(),
                    name: task.info.name,
                    stopped,
                    code,
                    detail: output.detail(code == Some(0)),
                });
                return;
            }
            // 大量输出时合并界面刷新，退出时总会额外通知一次，不遗漏最后一条。
            if updated && last_notice.elapsed() >= Duration::from_millis(100) {
                self.emit(Change::Logs(id.into()));
                last_notice = Instant::now();
                updated = false;
            }
        }
    }
}

impl Task {
    fn request_stop(&mut self) -> io::Result<bool> {
        if self.info.stopping {
            return Ok(false);
        }
        let Some(child) = &self.child else {
            return Ok(false);
        };
        signal_group(child, libc::SIGTERM)?;
        self.info.stopping = true;
        self.stop_deadline = Some(Instant::now() + STOP_GRACE);
        Ok(true)
    }

    fn poll(&mut self) -> Option<io::Result<ExitStatus>> {
        let child = self.child.as_mut()?;
        if let Some(deadline) = self.stop_deadline {
            // 宽限期内不回收组长，避免 PID 被复用后误杀另一个进程组。
            if Instant::now() < deadline {
                return None;
            }
            let _ = signal_group(child, libc::SIGKILL);
        }
        match child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => {
                self.child = None;
                Some(Ok(status))
            }
            Err(error) => {
                self.terminate();
                Some(Err(error))
            }
        }
    }

    fn terminate(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = signal_group(&child, libc::SIGKILL);
            let _ = child.wait();
        }
    }
}

fn signal_group(child: &Child, signal: libc::c_int) -> io::Result<()> {
    // SAFETY: 子进程由 process_group(0) 创建且尚未回收，负 PID 只指向该任务的进程组。
    if unsafe { libc::kill(-(child.id() as libc::pid_t), signal) } == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(error)
    }
}
