use super::*;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

fn runner() -> (Runner, Receiver<Change>) {
    let (events, receiver) = mpsc::channel();
    (
        Runner::new(move |event| {
            let _ = events.send(event);
        }),
        receiver,
    )
}

// 每次只等待目标事件，测试不依赖输出分块数或线程调度顺序。
fn until(events: &Receiver<Change>, mut accept: impl FnMut(&Change) -> bool) -> Change {
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if accept(&event) {
            return event;
        }
    }
}

fn finished(events: &Receiver<Change>) -> Change {
    until(events, |event| matches!(event, Change::Finished { .. }))
}

fn text(runner: &Runner, id: &str, stream: &str) -> String {
    runner
        .logs(id)
        .into_iter()
        .filter(|entry| entry.stream == stream)
        .map(|entry| entry.message)
        .collect()
}

#[test]
fn failure_drains_both_streams_and_the_same_id_can_run_again() {
    let (runner, events) = runner();
    runner
        .start("a", "Demo", "printf 'ready'; printf '错误' >&2; exit 7")
        .unwrap();
    assert!(
        matches!(finished(&events), Change::Finished {ref id, ref name, stopped: false,
        code: Some(7), ref detail} if id == "a" && name == "Demo" && detail == "错误")
    );
    assert!(runner.running().is_empty());
    assert_eq!(text(&runner, "a", "stdout"), "ready");
    assert_eq!(text(&runner, "a", "stderr"), "错误");
    assert!(runner.logs("a").iter().all(|entry| entry.timestamp > 0));
    runner.start("a", "Demo", "printf again").unwrap();
    assert!(
        matches!(finished(&events), Change::Finished {code: Some(0), detail,..} if detail == "again")
    );
    assert_eq!(text(&runner, "a", "stdout"), "readyagain");
    runner.clear("a");
    assert!(runner.logs("a").is_empty());
}

#[test]
fn streams_output_before_exit_rejects_duplicates_and_stops_on_request() {
    let (runner, events) = runner();
    runner.start("a", "Long", "printf ready; sleep 10").unwrap();
    until(&events, |event| {
        matches!(event, Change::Logs(id) if id == "a") && text(&runner, "a", "stdout") == "ready"
    });
    assert_eq!(runner.running()[0].name, "Long");
    assert!(runner.start("a", "Duplicate", "true").is_err());
    runner.stop("a").unwrap();
    assert!(runner.running()[0].stopping);
    assert!(matches!(
        finished(&events),
        Change::Finished { stopped: true, .. }
    ));
    assert!(runner.running().is_empty());
    assert!(text(&runner, "a", "system").ends_with("Stopped"));
}

#[test]
fn split_multibyte_utf8_survives_delayed_writes() {
    let (runner, events) = runner();
    runner
        .start("b", "UTF8", r"printf '\344'; sleep 0.2; printf '\270\255'")
        .unwrap();
    finished(&events);
    assert_eq!(text(&runner, "b", "stdout"), "中");
}

#[test]
fn high_volume_output_is_bounded_and_keeps_the_tail() {
    let (runner, events) = runner();
    let started = Instant::now();
    runner
        .start("c", "Flood", "head -c 4000000 /dev/zero; printf last")
        .unwrap();
    let mut changes = 0;
    until(&events, |event| {
        changes += u128::from(matches!(event, Change::Logs(_)));
        matches!(event, Change::Finished { .. })
    });
    assert!(changes <= 2 + started.elapsed().as_millis() / 100);
    let entries = runner.logs("c");
    assert!(entries.len() <= 1000);
    assert!(
        entries
            .iter()
            .map(|entry| entry.message.len())
            .sum::<usize>()
            <= 1024 * 1024
    );
    assert!(text(&runner, "c", "stdout").ends_with("last"));
}

#[test]
fn shutdown_cleans_up_all_active_tasks() {
    let (runner, _) = runner();
    runner.start("d", "A", "sleep 10").unwrap();
    runner.start("e", "B", "sleep 10").unwrap();
    assert_eq!(runner.running().len(), 2);
    runner.shutdown();
    assert!(runner.running().is_empty());
    assert!(runner.start("f", "Too late", "true").is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn terminal_command_stays_one_argument_separate_from_applescript() {
    let script = "-e 'text with quotes'\nprintf \"多行\"";
    let process = terminal_process(script);
    let args: Vec<_> = process.get_args().collect();
    assert_eq!(process.get_program(), "/usr/bin/osascript");
    assert_eq!(args.last().and_then(|arg| arg.to_str()), Some(script));
    assert!(args.contains(&std::ffi::OsStr::new("--")));
    assert!(
        args.iter()
            .any(|arg| arg.to_string_lossy().contains("item 1 of argv"))
    );
}

#[test]
fn invalid_byte_does_not_corrupt_next_split_character() {
    let (runner, events) = runner();
    runner
        .start(
            "utf8",
            "UTF8",
            r"printf '\377\344'; sleep 0.2; printf '\270\255'",
        )
        .unwrap();
    finished(&events);
    assert_eq!(text(&runner, "utf8", "stdout"), "�中");
}

#[test]
fn stop_signals_the_whole_pipeline_without_affecting_other_tasks() {
    let (runner, events) = runner();
    runner.start("other", "Independent", "sleep 10").unwrap();
    runner
        .start(
            "parent",
            "Pipeline",
            r#"/bin/sh -c 'trap "printf closed; exit 0" TERM; printf ready; sleep 10' & wait"#,
        )
        .unwrap();
    until(&events, |event| {
        matches!(event, Change::Logs(id) if id == "parent")
            && text(&runner, "parent", "stdout") == "ready"
    });
    runner.stop("parent").unwrap();
    assert!(
        matches!(finished(&events), Change::Finished {id, stopped: true, ..} if id == "parent")
    );
    assert_eq!(text(&runner, "parent", "stdout"), "readyclosed");
    assert_eq!(runner.running()[0].id, "other");
    runner.shutdown();
}

#[test]
fn shutdown_allows_tasks_to_handle_term_before_forced_cleanup() {
    let (runner, events) = runner();
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("closed");
    let command = format!(
        r#"trap 'printf done > "{}"; exit 0' TERM; printf ready; sleep 10"#,
        marker.display()
    );
    runner.start("close", "Close", &command).unwrap();
    until(&events, |event| {
        matches!(event, Change::Logs(id) if id == "close")
            && text(&runner, "close", "stdout") == "ready"
    });
    runner.shutdown();
    assert!(marker.exists());
}

#[test]
fn shutdown_drains_without_dispatching_into_the_closing_window() {
    let (runner, events) = runner();
    runner
        .start(
            "close",
            "Close",
            r#"trap 'printf shutting; exit 0' TERM; printf ready; sleep 10"#,
        )
        .unwrap();
    until(&events, |event| {
        matches!(event, Change::Logs(id) if id == "close")
            && text(&runner, "close", "stdout") == "ready"
    });
    runner.shutdown();
    runner.shutdown();
    assert!(events.try_recv().is_err());
}

#[test]
fn running_snapshot_preserves_menu_launch_order() {
    let (runner, _) = runner();
    let ids = ["b", "z", "a", "c", "f", "d"];
    for id in ids {
        runner.start(id, id, "sleep 10").unwrap();
    }
    let running = runner.running();
    runner.shutdown();
    assert_eq!(
        running
            .iter()
            .map(|task| task.id.as_str())
            .collect::<Vec<_>>(),
        ids
    );
}

#[test]
fn repeated_stop_cleans_up_a_process_that_ignores_term() {
    let (runner, events) = runner();
    runner
        .start(
            "stubborn",
            "Stubborn",
            "trap '' TERM; printf ready; sleep 10",
        )
        .unwrap();
    until(&events, |event| {
        matches!(event, Change::Logs(id) if id == "stubborn")
            && text(&runner, "stubborn", "stdout") == "ready"
    });
    runner.stop("stubborn").unwrap();
    runner.stop("stubborn").unwrap();
    assert!(matches!(
        finished(&events),
        Change::Finished {
            stopped: true,
            code: None,
            ..
        }
    ));
    assert_eq!(
        text(&runner, "stubborn", "system")
            .matches("Stopping...")
            .count(),
        1
    );
}
