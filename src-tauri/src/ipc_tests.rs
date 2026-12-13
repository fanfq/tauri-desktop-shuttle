//! 仅替换窗口运行时，使用正式 IPC 处理器、临时配置目录及真实的本地子进程。
use super::*;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tauri::{
    WebviewWindowBuilder,
    ipc::{CallbackFn, InvokeBody},
    test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets},
    webview::InvokeRequest,
};

#[test]
fn command_lifecycle_through_webview_ipc() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let app = mock_builder()
        .manage(Shuttle {
            catalog: Mutex::new(Catalog::new(path.clone(), None)),
            runner: Runner::new(|_| {}),
            zh: false,
            warnings: Mutex::default(),
        })
        .invoke_handler(tauri::generate_handler![
            save_configs,
            run_command,
            running_tasks,
            stop_command,
            command_logs,
            clear_logs
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let view = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let invoke = |cmd: &str, body: Value| {
        get_ipc_response(
            &view,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body: InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|r| r.deserialize::<Value>().unwrap())
    };

    let configs = json!([{
        "id": "local", "name": "本地测试", "category": "General",
        "command": "printf 'ready'; printf '提示' >&2; sleep 10",
        "runAtLogin": true, "runInTerminal": false
    }]);
    let id = json!({"id": "local"});
    invoke(
        "save_configs",
        json!({"configs": configs, "imported": false}),
    )
    .unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(saved, configs);
    assert_eq!(invoke("running_tasks", json!({})).unwrap(), json!([]));
    // 只允许通过已保存的 ID 启动，IPC 参数不能提供任意脚本。
    assert!(
        invoke(
            "run_command",
            json!({"id": "unknown", "command": "printf other"})
        )
        .is_err()
    );
    invoke("run_command", id.clone()).unwrap();
    assert_eq!(
        invoke("running_tasks", json!({})).unwrap(),
        json!([{"id": "local", "name": "本地测试", "stopping": false}])
    );
    assert!(invoke("save_configs", json!({"configs": [], "imported": true})).is_err());

    // 等待实测日志，而非固定等待 shell 启动；每次轮询均经过 JSON IPC 边界。
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let logs = invoke("command_logs", id.clone()).unwrap();
        let rows = logs.as_array().unwrap();
        // 登录 shell 的启动输出可能同一批到达，也可能分块读取。
        let stream_text = |stream: &str| {
            rows.iter()
                .filter(|row| row["stream"] == stream && row["timestamp"].is_u64())
                .map(|row| row["message"].as_str().unwrap())
                .collect::<String>()
        };
        if stream_text("stdout").contains("ready") && stream_text("stderr").contains("提示") {
            break;
        }
        assert!(Instant::now() < deadline, "Missing live output: {logs}");
        std::thread::sleep(Duration::from_millis(25));
    }

    invoke("stop_command", id.clone()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while invoke("running_tasks", json!({})).unwrap() != json!([]) {
        assert!(Instant::now() < deadline, "Command did not stop");
        std::thread::sleep(Duration::from_millis(25));
    }
    // 停止仍保留会话日志，只有明确清除后列表才为空。
    let history = invoke("command_logs", id.clone()).unwrap();
    assert!(!history.as_array().unwrap().is_empty());
    invoke("clear_logs", id.clone()).unwrap();
    assert_eq!(invoke("command_logs", id).unwrap(), json!([]));
}
