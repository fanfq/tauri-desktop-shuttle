use super::*;

fn demo(id: &str) -> Config {
    Config {
        id: id.into(),
        name: id.into(),
        category: "General".into(),
        command: "printf ok".into(),
        run_at_login: true,
        run_in_terminal: false,
    }
}

#[test]
fn copies_flutter_only_on_first_launch_and_never_writes_it() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("FlutterShuttle/config.json");
    let path = dir.path().join("com.fanfq.shuttle/config.json");
    storage::save(&legacy, &[demo("original")]).unwrap();
    let mut catalog = Catalog::new(path.clone(), Some(legacy.clone()));
    assert_eq!(catalog.get().unwrap(), &[demo("original")]);
    assert_eq!(storage::load(&path).unwrap(), [demo("original")]);
    catalog.replace(vec![], &[], false).unwrap();
    assert_eq!(storage::load(&legacy).unwrap(), [demo("original")]);
    assert!(Catalog::new(path, Some(legacy)).get().unwrap().is_empty());
}

#[test]
fn broken_config_is_recoverable_and_cannot_be_silently_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, "[").unwrap();
    let mut catalog = Catalog::new(path.clone(), None);
    assert!(catalog.get().is_err());
    assert!(catalog.replace(vec![], &[], false).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "[");
    storage::save(&path, &[demo("fixed")]).unwrap();
    assert_eq!(catalog.get().unwrap(), &[demo("fixed")]);
    let mut invalid = demo("fixed");
    invalid.command.clear();
    assert!(catalog.replace(vec![invalid], &[], false).is_err());
    assert_eq!(catalog.get().unwrap(), &[demo("fixed")]);
}

#[test]
fn cannot_detach_a_running_command_by_import_or_delete() {
    let dir = tempfile::tempdir().unwrap();
    let mut catalog = Catalog::new(dir.path().join("config.json"), None);
    catalog.get().unwrap();
    catalog.replace(vec![demo("active")], &[], false).unwrap();
    let running = [RunningTask {
        id: "active".into(),
        name: "active".into(),
        stopping: true,
    }];
    assert!(catalog.replace(vec![], &running, false).is_err());
    let next = vec![demo("active"), demo("extra")];
    assert!(catalog.replace(next.clone(), &running, true).is_err());
    catalog.replace(next.clone(), &running, false).unwrap();
    assert_eq!(catalog.get().unwrap(), next);
}

#[test]
fn ordinary_launch_never_runs_commands_and_login_includes_both_modes() {
    let mut terminal = demo("terminal");
    terminal.run_in_terminal = true;
    let mut manual = demo("manual");
    manual.run_at_login = false;
    let all = [demo("server"), manual, terminal.clone()];
    assert!(login_commands(&all, false).is_empty());
    assert_eq!(login_commands(&all, true), vec![demo("server"), terminal]);
}
