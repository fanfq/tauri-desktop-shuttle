//! 托盘、窗口显隐和登录项留在原生层，隐藏 WebView 不会中止后台任务。
use tauri::{
    App, AppHandle, Manager, Runtime, WindowEvent, Wry,
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
};
#[cfg(not(target_os = "macos"))]
use tauri_plugin_autostart::ManagerExt;

const OPEN: &str = "shuttle-open";
const QUIT: &str = "shuttle-quit";
pub const LOGIN_FLAG: &str = "--launched-at-login";

#[cfg(not(target_os = "macos"))]
pub fn autostart<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_autostart::Builder::new()
        .app_name("com.fanfq.shuttle.loginitem")
        .arg(LOGIN_FLAG)
        .build()
}

#[derive(Debug, Eq, PartialEq)]
struct TrayText {
    running: &'static str,
    tasks: Vec<String>,
    open: &'static str,
    quit: &'static str,
}

fn tray_text(names: &[String], zh: bool) -> TrayText {
    let tasks = if names.is_empty() {
        vec![if zh { "无" } else { "None" }.to_owned()]
    } else {
        // 原生菜单把 & 解析为助记键。保留任务名中的 &，并避免换行和控制字符破坏菜单布局。
        names
            .iter()
            .map(|name| name.replace(char::is_control, " ").replace('&', "&&"))
            .collect()
    };
    TrayText {
        running: if zh { "正在执行" } else { "Running" },
        tasks,
        open: if zh {
            "打开管理页面"
        } else {
            "Open Management Window"
        },
        quit: if zh { "退出 Shuttle" } else { "Quit Shuttle" },
    }
}

// Linux 不支持替换整个托盘菜单，所有平台都保留同一个 Menu 并更新其中的条目。
struct TrayMenu(Menu<Wry>);

fn populate(menu: &Menu<Wry>, text: TrayText) -> tauri::Result<()> {
    let app = menu.app_handle();
    for index in (0..menu.items()?.len()).rev() {
        menu.remove_at(index)?;
    }
    // 只显示后台正在执行的名称，任务条目不可点击，名称也不参与动作 ID 的生成。
    menu.append(&MenuItem::new(app, text.running, false, None::<&str>)?)?;
    for task in text.tasks {
        menu.append(&MenuItem::new(app, task, false, None::<&str>)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        OPEN,
        text.open,
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        QUIT,
        text.quit,
        true,
        Some("CmdOrCtrl+Q"),
    )?)?;
    Ok(())
}

pub fn setup(app: &App, zh: bool) -> tauri::Result<()> {
    let window = app
        .get_webview_window("main")
        .ok_or(tauri::Error::WindowNotFound)?;
    let menu = Menu::new(app)?;
    populate(&menu, tray_text(&[], zh))?;
    TrayIconBuilder::with_id("shuttle")
        .icon(Image::from_bytes(include_bytes!("../icons/status.png"))?)
        .icon_as_template(false)
        .tooltip("Shuttle")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => show(app),
            QUIT => app.exit(0),
            _ => {}
        })
        .build(app)?;
    app.manage(TrayMenu(menu));

    // 先确保托盘创建成功，再接管关闭按钮，避免用户隐藏窗口后无法找回应用。
    let main = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Err(error) = main.hide() {
                eprintln!("Cannot hide Shuttle: {error}");
                return;
            }
            #[cfg(target_os = "macos")]
            if let Err(error) = main
                .app_handle()
                .set_activation_policy(tauri::ActivationPolicy::Accessory)
            {
                eprintln!("Cannot hide Shuttle from the Dock: {error}");
            }
        }
    });
    Ok(())
}

/// 由主线程处理任务变更，保持菜单更新顺序与最新任务快照一致。
pub fn refresh(app: &AppHandle, names: &[String], zh: bool) -> tauri::Result<()> {
    populate(&app.state::<TrayMenu>().0, tray_text(names, zh))
}

/// 托盘打开、Finder 重新打开和第二次启动共用此入口，兼顾隐藏与最小化两种状态。
pub fn show(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
        let _ = app.show();
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// 从系统登记状态读取开关，不把全局自启设置混入可导入的命令配置。
#[cfg(not(target_os = "macos"))]
pub fn login_enabled<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    app.autolaunch()
        .is_enabled()
        .map_err(|error| error.to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn set_login_enabled<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
pub fn login_enabled<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    mac_login::LoginItem::current(app)?.enabled()
}

#[cfg(target_os = "macos")]
pub fn set_login_enabled<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> Result<(), String> {
    mac_login::LoginItem::current(app)?.set(enabled)
}

#[cfg(target_os = "macos")]
mod mac_login {
    use super::*;
    use plist::{Dictionary, Value};
    use std::{
        env, fs,
        io::ErrorKind,
        path::{Path, PathBuf},
    };
    use tempfile::NamedTempFile;

    // 与 Flutter 的 com.fluttershuttle.loginitem 完全独立，开关只操作自己的 plist。
    const LABEL: &str = "com.fanfq.shuttle.loginitem";

    pub struct LoginItem {
        path: PathBuf,
        executable: PathBuf,
    }

    impl LoginItem {
        pub fn current<R: Runtime>(app: &AppHandle<R>) -> Result<Self, String> {
            let home = app.path().home_dir().map_err(|e| e.to_string())?;
            let executable = env::current_exe()
                .and_then(fs::canonicalize)
                .map_err(|e| e.to_string())?;
            Ok(Self::new(&home, executable))
        }

        fn new(home: &Path, executable: PathBuf) -> Self {
            Self {
                path: home
                    .join("Library/LaunchAgents")
                    .join(format!("{LABEL}.plist")),
                executable,
            }
        }

        fn read(&self) -> Result<Option<Dictionary>, String> {
            // 不跟随指向其他登录项的软链接，也不覆盖恰好同名但 Label 不同的有效配置。
            match self.path.symlink_metadata() {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.to_string()),
                Ok(metadata) if !metadata.is_file() => {
                    return Err("Invalid Shuttle login item path".into());
                }
                Ok(_) => {}
            }
            match Value::from_file(&self.path) {
                Ok(Value::Dictionary(dict))
                    if dict.get("Label").and_then(Value::as_string) == Some(LABEL) =>
                {
                    Ok(Some(dict))
                }
                Ok(_) => Err("Another login item uses the Shuttle plist path".into()),
                Err(e) if e.is_io() => Err(e.to_string()),
                // 损坏的 XML 不算启用，用户重新开启时可修复旧版本未转义的路径。
                Err(_) => Ok(None),
            }
        }

        fn definition(&self) -> Result<Dictionary, String> {
            let exe = self
                .executable
                .to_str()
                .ok_or("Invalid Shuttle executable path")?;
            let mut dict = Dictionary::new();
            dict.insert("Label".into(), LABEL.into());
            dict.insert(
                "ProgramArguments".into(),
                Value::Array(vec![exe.into(), LOGIN_FLAG.into()]),
            );
            dict.insert("RunAtLoad".into(), true.into());
            Ok(dict)
        }

        pub fn enabled(&self) -> Result<bool, String> {
            let Some(actual) = self.read()? else {
                return Ok(false);
            };
            // 应用移动后，旧路径的启动项不能代表当前副本，也不在读取时擅自改写。
            Ok(!actual.contains_key("Program")
                && actual.get("Disabled").and_then(Value::as_boolean) != Some(true)
                && self
                    .definition()?
                    .iter()
                    .all(|(key, value)| actual.get(key) == Some(value)))
        }

        pub fn set(&self, enabled: bool) -> Result<(), String> {
            self.read()?;
            if !enabled {
                return match fs::remove_file(&self.path) {
                    Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
                    result => result.map_err(|e| e.to_string()),
                };
            }
            // 交给 plist 序列化以转义路径中的 &、< 等字符。同目录写入再原子替换，失败保留旧项。
            let dir = self.path.parent().expect("LaunchAgents");
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let mut temp = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
            Value::Dictionary(self.definition()?)
                .to_writer_xml(&mut temp)
                .map_err(|e| e.to_string())?;
            temp.as_file().sync_all().map_err(|e| e.to_string())?;
            temp.persist(&self.path).map_err(|e| e.error.to_string())?;
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        // 所有路径从临时目录注入，测试不读取系统主目录，也不注册实际登录项。
        #[test]
        fn round_trip_escapes_paths_and_keeps_flutter_login_item() {
            let home = tempfile::tempdir().unwrap();
            let exe = home
                .path()
                .join("中文 R&D <test>/Shuttle.app/Contents/MacOS/Shuttle");
            let item = LoginItem::new(home.path(), exe.clone());
            let dir = home.path().join("Library/LaunchAgents");
            fs::create_dir_all(&dir).unwrap();
            let legacy = dir.join("com.fluttershuttle.loginitem.plist");
            fs::write(&legacy, "legacy-test").unwrap();
            assert!(!item.enabled().unwrap());
            item.set(true).unwrap();
            assert!(item.enabled().unwrap());
            let path = dir.join("com.fanfq.shuttle.loginitem.plist");
            let plist = Value::from_file(&path).unwrap();
            let dict = plist.as_dictionary().unwrap();
            assert_eq!(
                dict["Label"].as_string(),
                Some("com.fanfq.shuttle.loginitem")
            );
            assert_eq!(dict["RunAtLoad"].as_boolean(), Some(true));
            let args = dict["ProgramArguments"].as_array().unwrap();
            assert_eq!(args.len(), 2);
            assert_eq!(args[0].as_string(), exe.to_str());
            assert_eq!(args[1].as_string(), Some("--launched-at-login"));
            item.set(false).unwrap();
            item.set(false).unwrap();
            assert!(!item.enabled().unwrap());
            assert!(!path.exists());
            assert_eq!(fs::read_to_string(legacy).unwrap(), "legacy-test");
        }

        #[test]
        fn moved_app_requires_explicit_reenable() {
            let home = tempfile::tempdir().unwrap();
            let old = LoginItem::new(home.path(), home.path().join("Downloads/Shuttle"));
            let moved = LoginItem::new(home.path(), home.path().join("Applications/Shuttle"));
            old.set(true).unwrap();
            assert!(!moved.enabled().unwrap());
            assert!(old.enabled().unwrap());
            moved.set(true).unwrap();
            assert!(moved.enabled().unwrap());
            assert!(!old.enabled().unwrap());
        }

        #[test]
        fn malformed_path_is_repaired_only_on_explicit_enable() {
            let home = tempfile::tempdir().unwrap();
            let item = LoginItem::new(home.path(), home.path().join("R&D/Shuttle"));
            item.set(true).unwrap();
            // 模拟旧版直接拼接未转义的可执行文件路径。
            let broken = fs::read_to_string(&item.path)
                .unwrap()
                .replace("&amp;", "&");
            fs::write(&item.path, &broken).unwrap();
            assert!(!item.enabled().unwrap());
            assert_eq!(fs::read_to_string(&item.path).unwrap(), broken);
            item.set(true).unwrap();
            assert!(item.enabled().unwrap());
        }

        #[test]
        fn rejects_foreign_agent_and_symlink_at_own_path() {
            let home = tempfile::tempdir().unwrap();
            let item = LoginItem::new(home.path(), home.path().join("Shuttle"));
            fs::create_dir_all(item.path.parent().unwrap()).unwrap();
            let mut other = item.definition().unwrap();
            other.insert("Label".into(), "com.example.other".into());
            Value::Dictionary(other).to_file_xml(&item.path).unwrap();
            let original = fs::read(&item.path).unwrap();
            assert!(item.set(true).is_err());
            assert!(item.set(false).is_err());
            assert_eq!(fs::read(&item.path).unwrap(), original);
            let target = item.path.with_file_name("com.example.other.plist");
            fs::rename(&item.path, &target).unwrap();
            std::os::unix::fs::symlink(&target, &item.path).unwrap();
            assert!(item.set(true).is_err());
            assert!(item.set(false).is_err());
            assert!(item.path.is_symlink());
            assert_eq!(fs::read(target).unwrap(), original);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_localized_empty_state_and_actions() {
        assert_eq!(
            tray_text(&[], false),
            TrayText {
                running: "Running",
                tasks: vec!["None".into()],
                open: "Open Management Window",
                quit: "Quit Shuttle",
            }
        );
        assert_eq!(
            tray_text(&[], true),
            TrayText {
                running: "正在执行",
                tasks: vec!["无".into()],
                open: "打开管理页面",
                quit: "退出 Shuttle",
            }
        );
    }

    #[test]
    fn renders_all_tasks_in_order_without_interpreting_menu_shortcuts() {
        let names = ["R&D".to_owned(), "中文\n任务".to_owned(), "R&D".to_owned()];
        for zh in [true, false] {
            assert_eq!(
                tray_text(&names, zh).tasks,
                vec!["R&&D", "中文 任务", "R&&D"]
            );
        }
    }
}
