//! The data file through the real shared library, including several processes and killed ones.
//! Every file lives in a temporary folder.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::bridge::{Bridge, Task};
use crate::store_location;

struct TempFolder(PathBuf);

impl TempFolder {
    fn new(name: &str) -> Self {
        let folder = format!("bloody-board-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&path).expect("create temporary folder");
        Self(path)
    }

    fn store(&self) -> String {
        self.0.join("store.db").to_str().unwrap().to_string()
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `child_process` below in a new process.
fn spawn_child(job: &str, store: &str) -> Child {
    Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "--exact",
            "store_tests::child_process",
            "--ignored",
            "--nocapture",
        ])
        .env("BLOODY_BOARD_TEST_JOB", job)
        .env("BLOODY_BOARD_TEST_STORE", store)
        .stdout(Stdio::piped())
        .spawn()
        .expect("start child")
}

/// Not a test of its own: the work that `spawn_child` starts. Prints `saved <id>` once the core has
/// reported a save.
#[test]
#[ignore = "started by the tests in this file"]
fn child_process() {
    let (Ok(job), Ok(store)) = (
        std::env::var("BLOODY_BOARD_TEST_JOB"),
        std::env::var("BLOODY_BOARD_TEST_STORE"),
    ) else {
        return;
    };
    let bridge = Bridge::open(&store).expect("open in child");
    let report = |id: &str| {
        let mut out = std::io::stdout().lock();
        writeln!(out, "saved {id}")
            .and_then(|()| out.flush())
            .expect("report");
    };
    match job.as_str() {
        "add-tasks" => {
            let project = bridge.projects(false).expect("projects")[0].id.clone();
            let lane = bridge.lanes(&project).expect("lanes")[0].id.clone();
            for _ in 0..25 {
                report(
                    &bridge
                        .create_task(&lane, "Added", false)
                        .expect("create task")
                        .id,
                );
            }
        }
        "create-store" => {
            report(
                &bridge
                    .create_project("First", None)
                    .expect("create project")
                    .id,
            );
        }
        // Each project is one transaction that writes seven rows.
        "add-projects" => loop {
            report(
                &bridge
                    .create_project("Crash", None)
                    .expect("create project")
                    .id,
            );
        },
        // Four transactions, each a change with its history entry.
        "change-tasks" => {
            let project = bridge.projects(false).expect("projects")[0].id.clone();
            let lanes = bridge.lanes(&project).expect("lanes");
            loop {
                let task = bridge
                    .create_task(&lanes[1].id, "New", false)
                    .expect("create task");
                let mut edited = task.clone();
                edited.title = "Edited".to_string();
                bridge.update_task_from(&task, &edited).expect("edit task");
                bridge
                    .move_task(&task.id, &lanes[2].id, 0)
                    .expect("move task");
                bridge.archive_task(&task.id).expect("archive task");
                report(&task.id);
            }
        }
        other => panic!("unknown job {other}"),
    }
}

/// `/usr/bin/sqlite3`'s own opinion of the file, where it is installed.
fn check_with_sqlite(store: &str) {
    let Ok(output) = Command::new("/usr/bin/sqlite3")
        .args([store, "PRAGMA integrity_check; PRAGMA foreign_key_check;"])
        .output()
    else {
        eprintln!("sqlite3 is not installed; its checks were skipped");
        return;
    };
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
}

#[test]
fn a_board_survives_closing_and_reopening() {
    let folder = TempFolder::new("reopen");
    let (project, task) = {
        let bridge = Bridge::open(&folder.store()).expect("create store");
        let project = bridge.create_project("Kept", None).expect("project");
        let lane = bridge.lanes(&project.id).expect("lanes")[1].id.clone();
        let task = bridge
            .create_task(&lane, "It's \"kept\" ü", false)
            .expect("task");
        (project, task)
    };
    let bridge = Bridge::open(&folder.store()).expect("reopen store");
    assert_eq!(
        bridge.projects(false).expect("projects"),
        vec![project.clone()]
    );
    assert_eq!(
        bridge.tasks(&project.id).expect("tasks"),
        vec![task.clone()]
    );
    let next = bridge
        .create_task(&task.lane_id, "Next", false)
        .expect("next task");
    assert_ne!(next.id, task.id);
    assert_eq!(next.number, task.number + 1);
    // A store in memory shares nothing with it.
    assert!(
        Bridge::open("")
            .expect("memory")
            .projects(true)
            .expect("projects")
            .is_empty()
    );
    drop(bridge);
    check_with_sqlite(&folder.store());
}

#[test]
fn a_file_that_is_not_ours_does_not_open() {
    let folder = TempFolder::new("refused");
    let text = "My notes, which are not a board but are long enough to look like a file header.";
    std::fs::write(folder.store(), text).expect("write notes");
    let error = Bridge::open(&folder.store()).err().expect("refused");
    assert_eq!(error.kind, "storage");
    assert!(
        error.message.contains("is not a Bloody Board data file"),
        "{error}"
    );
    assert_eq!(
        std::fs::read_to_string(folder.store()).expect("read notes"),
        text
    );
}

#[test]
fn the_app_uses_its_own_data_file() {
    let location = |chosen: Option<&str>| {
        store_location(chosen.map(OsString::from), PathBuf::from("/data")).expect("location")
    };
    assert_eq!(location(None), "/data/bloody-board/store.db");
    assert_eq!(location(Some("")), "/data/bloody-board/store.db");
    assert_eq!(location(Some("/elsewhere/my.db")), "/elsewhere/my.db");
}

#[test]
fn processes_writing_at_once_lose_nothing() {
    let folder = TempFolder::new("writers");
    let bridge = Bridge::open(&folder.store()).expect("create store");
    let project = bridge.create_project("Shared", None).expect("project").id;
    let before = bridge.data_version().expect("version");
    let children: Vec<Child> = (0..4)
        .map(|_| spawn_child("add-tasks", &folder.store()))
        .collect();
    for child in children {
        let output = child.wait_with_output().expect("wait");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
    assert!(bridge.data_version().expect("version") > before);
    let mut numbers: Vec<i64> = bridge
        .tasks(&project)
        .expect("tasks")
        .iter()
        .map(|task| task.number)
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=100).collect::<Vec<i64>>());
    drop(bridge);
    check_with_sqlite(&folder.store());
}

#[test]
fn processes_creating_the_same_file_share_it() {
    for round in 0..8 {
        let folder = TempFolder::new(&format!("creators-{round}"));
        let children: Vec<Child> = (0..8)
            .map(|_| spawn_child("create-store", &folder.store()))
            .collect();
        for child in children {
            assert!(
                child.wait_with_output().expect("wait").status.success(),
                "round {round}"
            );
        }
        let bridge = Bridge::open(&folder.store()).expect("open store");
        assert_eq!(
            bridge.projects(false).expect("projects").len(),
            8,
            "round {round}"
        );
    }
}

#[test]
fn killed_processes_leave_whole_transactions() {
    let folder = TempFolder::new("killed");
    let mut random = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .subsec_nanos() as u64;
    let mut saved: Vec<String> = Vec::new();
    let started = Instant::now();
    for round in 1..=40 {
        let mut child = spawn_child("add-projects", &folder.store());
        let mut lines = BufReader::new(child.stdout.take().expect("stdout")).lines();
        let mut acknowledged = |line: String| {
            // The test harness may print its own text on the same line.
            if let Some((_, id)) = line.split_once("saved ") {
                saved.push(id.to_string());
                return true;
            }
            false
        };
        while !acknowledged(
            lines
                .next()
                .expect("child ended early")
                .expect("read child"),
        ) {}
        random = random
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        std::thread::sleep(Duration::from_micros((random >> 33) % 8000));
        child.kill().expect("kill child");
        let status = child.wait().expect("wait for child");
        assert_eq!(status.signal(), Some(9), "round {round}: {status}");
        for line in lines.map_while(Result::ok) {
            acknowledged(line);
        }

        let bridge = Bridge::open(&folder.store()).expect("open after kill");
        let projects = bridge.projects(true).expect("projects");
        for id in &saved {
            assert!(
                projects.iter().any(|project| &project.id == id),
                "round {round} lost {id}"
            );
        }
        // A save may have finished just before the kill stopped its report: one per round at most.
        assert!(projects.len() <= saved.len() + round, "round {round}");
        for project in &projects {
            assert_eq!(
                bridge.lanes(&project.id).expect("lanes").len(),
                4,
                "round {round}"
            );
        }
        drop(bridge);
        check_with_sqlite(&folder.store());
    }
    eprintln!(
        "40 kills, {} acknowledged saves, {:?}",
        saved.len(),
        started.elapsed()
    );
}

#[test]
fn a_killed_process_never_leaves_a_change_without_its_history_or_the_reverse() {
    #[derive(serde::Deserialize)]
    struct Archived {
        ok: Vec<Task>,
    }
    let folder = TempFolder::new("killed-history");
    let project = {
        let bridge = Bridge::open(&folder.store()).expect("create store");
        bridge.create_project("Killed", None).expect("project").id
    };
    let mut partial = 0;
    for round in 1..=30u64 {
        let mut child = spawn_child("change-tasks", &folder.store());
        let mut lines = BufReader::new(child.stdout.take().expect("stdout")).lines();
        while !lines
            .next()
            .expect("child ended early")
            .expect("read child")
            .contains("saved ")
        {}
        std::thread::sleep(Duration::from_micros(round * 977 % 9000));
        child.kill().expect("kill child");
        let status = child.wait().expect("wait for child");
        assert_eq!(status.signal(), Some(9), "round {round}: {status}");

        let bridge = Bridge::open(&folder.store()).expect("open after kill");
        let lanes = bridge.lanes(&project).expect("lanes");
        let archived = bridge
            .call_raw(
                "archived_tasks",
                Some(&format!(r#"{{"project_id":"{project}"}}"#)),
            )
            .expect("archived tasks");
        let mut tasks = bridge.tasks(&project).expect("tasks");
        partial += tasks.len();
        // Finish what the kill cut short, so that the next round finds only its own leftovers.
        let left: Vec<String> = tasks.iter().map(|task| task.id.clone()).collect();
        tasks.extend(
            serde_json::from_str::<Archived>(&archived)
                .expect("list")
                .ok,
        );
        for task in &tasks {
            let history = bridge.task_history(&task.id).expect("history");
            let count = |field: &str| history.iter().filter(|entry| entry.field == field).count();
            assert_eq!(count("created"), 1, "round {round}");
            assert_eq!(
                count("title"),
                usize::from(task.title == "Edited"),
                "round {round}"
            );
            assert_eq!(
                count("status"),
                usize::from(task.lane_id == lanes[2].id),
                "round {round}"
            );
            assert_eq!(
                count("archived"),
                usize::from(task.archived_at.is_some()),
                "round {round}"
            );
        }
        for id in left {
            bridge.archive_task(&id).expect("archive leftover");
        }
        drop(bridge);
        check_with_sqlite(&folder.store());
    }
    eprintln!("30 kills, {partial} of them between a task's four changes");
}
