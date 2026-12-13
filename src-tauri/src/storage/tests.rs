use super::*;
use serde_json::json;
use tempfile::tempdir;

fn example() -> Config {
    Config {
        id: "1740071300134861".into(),
        name: "本地服务".into(),
        category: "Tools".into(),
        command: "cd '/tmp/测试 目录'\nprintf 'ok'\n".into(),
        run_at_login: true,
        run_in_terminal: true,
    }
}

#[test]
fn saves_and_reads_the_flutter_array_without_altering_command_text() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("nested/config.json");
    save(&path, &[example()]).unwrap();
    let document: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        document,
        json!([{
            "id": "1740071300134861", "name": "本地服务", "category": "Tools",
            "command": "cd '/tmp/测试 目录'\nprintf 'ok'\n",
            "runAtLogin": true, "runInTerminal": true
        }])
    );
    assert_eq!(load(&path).unwrap(), vec![example()]);
    assert_eq!(read_import(&path).unwrap(), vec![example()]);
    save(&path, &[]).unwrap();
    assert!(read_import(&path).unwrap().is_empty());
}

#[test]
fn missing_and_blank_files_mean_empty_only_for_local_startup() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    assert!(load(&path).unwrap().is_empty());
    assert!(!path.exists());
    assert!(read_import(&path).is_err());
    fs::write(&path, " \n").unwrap();
    assert!(load(&path).unwrap().is_empty());
    assert!(read_import(&path).is_err());
    assert!(load(dir.path()).is_err());
}

#[test]
fn legacy_defaults_are_applied_once_and_old_ids_are_preserved() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    let raw = r#"[
        {"command":"echo a"},
        {"name":null,"id":null,"command":"echo b","runInTerminal":null,"category":" "},
        {"id":"old","name":"Dev","command":"cd ~","runAtLogin":null,"category":" Tools "}
    ]"#;
    fs::write(&path, raw).unwrap();
    let configs = read_import(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    assert_eq!(configs.len(), 3);
    assert_ne!(configs[0].id, configs[1].id);
    for entry in &configs[..2] {
        assert!(!entry.id.is_empty());
        assert_eq!(entry.name, "Untitled");
        assert_eq!(entry.category, "General");
        assert!(!entry.run_at_login && !entry.run_in_terminal);
    }
    assert_eq!(configs[2].id, "old");
    assert_eq!(configs[2].category, "Tools");
    save(&path, &configs).unwrap();
    assert_eq!(load(&path).unwrap(), configs);
}

#[test]
fn one_invalid_entry_rejects_the_whole_document() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    for raw in [
        "{",
        r#"{"command":"echo hello"}"#,
        r#"[{"command":"ok"},42]"#,
        r#"[["1","a","b","echo",true,false]]"#,
        r#"[{"name":"empty command"}]"#,
        r#"[{"command":"   "}]"#,
        r#"[{"command":"ok","name":" "}]"#,
        r#"[{"command":"ok","id":" "}]"#,
        r#"[{"command":"ok","runAtLogin":"false"}]"#,
        r#"[{"command":"ok","id":"x"},{"command":"other","id":"x"}]"#,
        r#"[{"command":"echo\u0000"}]"#,
    ] {
        fs::write(&path, raw).unwrap();
        assert!(read_import(&path).is_err(), "{raw}");
        assert!(load(&path).is_err(), "{raw}");
    }
}

#[test]
fn failed_save_leaves_the_previous_file_untouched() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(&path, "[]").unwrap();
    let duplicate = [example(), example()];
    assert!(validate(&duplicate).is_err());
    assert!(save(&path, &duplicate).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "[]");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn replacement_is_private_and_does_not_truncate_existing_readers() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(&path, "[]").unwrap();
    let previous = dir.path().join("previous.json");
    fs::hard_link(&path, &previous).unwrap();
    save(&path, &[example()]).unwrap();
    assert_eq!(fs::read_to_string(previous).unwrap(), "[]");
    assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
}

#[test]
fn empty_category_from_the_editor_defaults_to_general() {
    for row in [
        json!({"id":"1","name":"Local","command":"echo hi"}),
        json!({"id":"1","name":"Local","command":"echo hi","category":"   "}),
    ] {
        let item: Config = serde_json::from_value(row).unwrap();
        assert_eq!(item.category, "General");
        validate(&[item]).unwrap();
    }
}

#[test]
fn cancelling_the_native_panel_is_distinct_from_an_empty_import() {
    assert_eq!(import_selection(None).unwrap(), None);
    assert!(!export_selection(None, &[example()]).unwrap());
    let dir = tempdir().unwrap();
    let path = dir.path().join("shuttle-configs.json");
    assert!(export_selection(Some(path.clone().into()), &[]).unwrap());
    assert_eq!(import_selection(Some(path.into())).unwrap(), Some(vec![]));
}
