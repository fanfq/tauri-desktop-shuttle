mod catalog;
mod desktop;
#[cfg(all(test, unix))]
mod ipc_tests;
mod runner;
mod storage;

use catalog::{Catalog, login_commands};
use runner::{Change, LogEntry, Runner, RunningTask};
use serde::Serialize;
use std::sync::{Mutex, MutexGuard};
use storage::Config;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_opener::OpenerExt;

struct Shuttle {
    catalog: Mutex<Catalog>,
    runner: Runner,
    zh: bool,
    warnings: Mutex<Vec<String>>,
}

impl Shuttle {
    fn catalog(&self) -> Result<MutexGuard<'_, Catalog>, String> {
        self.catalog
            .lock()
            .map_err(|_| "Configuration unavailable".into())
    }

    /// 启动时按已保存的 ID 查找命令。前端无需传递脚本、可执行文件路径或进程号。
    fn start(&self, id: &str) -> Result<(), String> {
        let mut catalog = self.catalog()?;
        let config = catalog
            .get()?
            .iter()
            .find(|c| c.id == id)
            .ok_or("Command not found")?;
        if config.run_in_terminal {
            let command = config.command.clone();
            // 系统可能弹出自动化权限确认框，这期间其他任务仍可启停和保存。
            drop(catalog);
            return runner::open_terminal(&command);
        }
        self.runner.start(id, &config.name, &config.command)
    }

    fn save(&self, configs: Vec<Config>, imported: bool) -> Result<(), String> {
        let mut catalog = self.catalog()?;
        let removed: Vec<_> = catalog
            .get()?
            .iter()
            .filter(|old| imported || !configs.iter().any(|new| new.id == old.id))
            .map(|c| c.id.clone())
            .collect();
        catalog.replace(configs, &self.runner.running(), imported)?;
        // 导入可能复用另一台设备上的 ID，不允许新命令继承旧命令的会话日志。
        for id in removed {
            self.runner.clear(&id);
        }
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    configs: Vec<Config>,
    version: String,
    login_enabled: bool,
    zh: bool,
    warnings: Vec<String>,
}

#[tauri::command]
async fn snapshot(app: AppHandle, state: State<'_, Shuttle>) -> Result<Snapshot, String> {
    let configs = state.catalog()?.get()?.to_vec();
    let mut warnings = state.warnings.lock().unwrap().clone();
    let login_enabled = desktop::login_enabled(&app).unwrap_or_else(|e| {
        warnings.push(e);
        false
    });
    Ok(Snapshot {
        configs,
        version: app.package_info().version.to_string(),
        login_enabled,
        zh: state.zh,
        warnings,
    })
}

#[tauri::command]
async fn save_configs(
    state: State<'_, Shuttle>,
    configs: Vec<Config>,
    imported: bool,
) -> Result<(), String> {
    state.save(configs, imported)
}

#[tauri::command]
async fn import_configs(app: AppHandle) -> Result<Option<Vec<Config>>, String> {
    // 先返回预览，用户确认后再通过 save_configs 整批替换。此处不启动任何命令。
    storage::pick_import(app).await
}

#[tauri::command]
async fn export_configs(app: AppHandle, state: State<'_, Shuttle>) -> Result<bool, String> {
    let configs = state.catalog()?.get()?.to_vec();
    storage::pick_export(app, configs).await
}

#[tauri::command]
async fn set_login(app: AppHandle, enabled: bool) -> Result<bool, String> {
    desktop::set_login_enabled(&app, enabled)?;
    desktop::login_enabled(&app)
}

#[tauri::command]
fn open_about(app: AppHandle) -> Result<(), String> {
    // 沿用 Flutter 项目已有的 About 地址，只允许打开固定的项目主页。
    app.opener()
        .open_url("https://github.com/fanfq/flutter_shuttle", None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_command<R: tauri::Runtime>(app: AppHandle<R>, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Shuttle>().start(&id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn stop_command(state: State<'_, Shuttle>, id: String) -> Result<(), String> {
    state.runner.stop(&id)
}

#[tauri::command]
fn running_tasks(state: State<'_, Shuttle>) -> Vec<RunningTask> {
    state.runner.running()
}

#[tauri::command]
async fn command_logs(state: State<'_, Shuttle>, id: String) -> Result<Vec<LogEntry>, String> {
    Ok(state.runner.logs(&id))
}

#[tauri::command]
fn clear_logs(state: State<'_, Shuttle>, id: String) {
    state.runner.clear(&id);
}

/// 事件只用于通知变化，真实状态保留在原生层。重载 WebView 和隐藏管理页都不会丢失任务。
fn notify(app: &AppHandle, change: Change) {
    match change {
        Change::Running => {
            let _ = app.emit("running-changed", ());
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let state = handle.state::<Shuttle>();
                let names: Vec<_> = state
                    .runner
                    .running()
                    .into_iter()
                    .map(|task| task.name)
                    .collect();
                if let Err(error) = desktop::refresh(&handle, &names, state.zh) {
                    eprintln!("Shuttle tray: {error}");
                }
            });
        }
        Change::Logs(id) => {
            let _ = app.emit("logs-changed", id);
        }
        Change::Finished {
            id,
            name,
            stopped,
            code,
            detail,
        } => {
            let _ = app.emit(
                "task-finished",
                serde_json::json!({
                    "id": id, "name": name, "stopped": stopped, "code": code, "detail": detail,
                }),
            );
        }
    }
}

fn prefers_chinese() -> bool {
    #[cfg(target_os = "macos")]
    let language = objc2_foundation::NSLocale::preferredLanguages()
        .firstObject()
        .map(|s| s.to_string())
        .unwrap_or_default();
    #[cfg(not(target_os = "macos"))]
    let language = std::env::var("LANG").unwrap_or_default();
    language.split(['-', '_', '.']).next() == Some("zh")
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let zh = prefers_chinese();
    desktop::setup(app, zh)?;
    let path = app.path().app_config_dir()?.join("config.json");
    #[cfg(target_os = "macos")]
    let legacy = Some(
        app.path()
            .home_dir()?
            .join("Library/Application Support/FlutterShuttle/config.json"),
    );
    #[cfg(not(target_os = "macos"))]
    let legacy = None;
    let handle = app.handle().clone();
    app.manage(Shuttle {
        catalog: Mutex::new(Catalog::new(path, legacy)),
        runner: Runner::new(move |change| notify(&handle, change)),
        zh,
        warnings: Mutex::default(),
    });

    // 登录启动只处理一次，不依赖 React 挂载次数，也不等待常驻服务退出再启动下一项。
    let state = app.state::<Shuttle>();
    let at_login = std::env::args_os()
        .skip(1)
        .any(|arg| arg == desktop::LOGIN_FLAG);
    if at_login {
        let commands = state
            .catalog()?
            .get()
            .map(|configs| login_commands(configs, at_login))
            .unwrap_or_default();
        for config in commands {
            if config.run_in_terminal {
                let app = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(error) = runner::open_terminal(&config.command) {
                        let message = format!("{} · {error}", config.name);
                        app.state::<Shuttle>()
                            .warnings
                            .lock()
                            .unwrap()
                            .push(message.clone());
                        let _ = app.emit("startup-error", message);
                    }
                });
            } else if let Err(error) = state.start(&config.id) {
                state
                    .warnings
                    .lock()
                    .unwrap()
                    .push(format!("{} · {error}", config.name));
            }
        }
    }
    Ok(())
}

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            desktop::show(app)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(desktop::autostart());
    builder
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            snapshot,
            save_configs,
            import_configs,
            export_configs,
            set_login,
            open_about,
            run_command,
            stop_command,
            running_tasks,
            command_logs,
            clear_logs
        ])
        .build(tauri::generate_context!())
        .expect("Failed to initialize Shuttle")
        .run(|app, event| match event {
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => desktop::show(app),
            RunEvent::Exit => app.state::<Shuttle>().runner.shutdown(),
            _ => {}
        });
}
