#![cfg(feature = "fake-source")]

use luciveho_core::{
    device::DeviceHost,
    import::{self, Checkpoint, RUN, Stream},
};
use luciveho_protocol::{BLOCK, Reply, Request, Resource};
use luciveho_store::{Result, Store};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    sync::{Mutex, atomic::AtomicU8},
    time::Duration,
};
use tempfile::tempdir;

fn fixture_root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn start(fault: &str) -> (DeviceHost, Vec<Resource>) {
    let mut device = DeviceHost::spawn(
        Path::new(env!("CARGO_BIN_EXE_luciveho-device")),
        &[
            (
                "LUCIVEHO_FIXTURES".into(),
                fixture_root().to_str().unwrap().into(),
            ),
            ("LUCIVEHO_FAULT".into(), fault.into()),
        ],
        Duration::from_secs(3),
    )
    .unwrap();
    device
        .call(Request::Open {
            id: "fake-prism".into(),
        })
        .unwrap();
    let (Reply::Page { resources, .. }, _) = device
        .call(Request::Enumerate {
            cursor: 0,
            limit: 100,
        })
        .unwrap()
    else {
        panic!("enumerate");
    };
    (device, resources)
}

fn job(
    root: &Path,
    source: &[Resource],
    duplicate: bool,
) -> (luciveho_store::Job, Vec<luciveho_store::FileEntry>) {
    let mut photos: Vec<_> = source
        .iter()
        .filter(|r| matches!(r.id.as_str(), "p1" | "p2"))
        .cloned()
        .collect();
    if duplicate {
        for photo in &mut photos {
            photo.name = "IMG_0001.JPG".into();
        }
    }
    import::new_job(
        "fake-prism".into(),
        root,
        false,
        photos
            .into_iter()
            .map(|r| (r.id.clone(), vec![r]))
            .collect(),
    )
    .unwrap()
}

fn run(store: &Mutex<Store>, job: &luciveho_store::Job, host: &mut dyn Stream) {
    import::execute(store, job, host, &AtomicU8::new(RUN), |_| Ok(()), |_| {}).unwrap();
}

#[test]
fn actual_import_collision_repeat_external_edit_and_reopen_sqlite() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("photos");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("IMG_0001.JPG"), b"user original").unwrap();
    let db = temp.path().join("log.sqlite");
    let store = Mutex::new(Store::open(&db).unwrap());
    let (mut host, resources) = start("");
    let (first, rows) = job(&root, &resources, true);
    store.lock().unwrap().add_job(&first, &rows).unwrap();
    run(&store, &first, &mut host);
    let boat = fs::read(fixture_root().join("mockups/assets/media/124.jpg")).unwrap();
    let other = fs::read(fixture_root().join("mockups/assets/media/65.jpg")).unwrap();
    assert_eq!(fs::read(root.join("IMG_0001 (2).JPG")).unwrap(), boat);
    assert_eq!(fs::read(root.join("IMG_0001 (3).JPG")).unwrap(), other);
    assert_eq!(
        fs::read(root.join("IMG_0001.JPG")).unwrap(),
        b"user original"
    );
    drop(store);
    let store = Mutex::new(Store::open(&db).unwrap());
    let stored = store.lock().unwrap().files(&first.id).unwrap();
    assert_eq!(stored[0].length, Some(boat.len() as u64));
    assert_eq!(
        stored[0].hash.as_deref(),
        Some(format!("{:x}", Sha256::digest(&boat)).as_str())
    );
    assert_eq!(stored[0].state, "committed");
    let (retry, rows) = job(&root, &resources, true);
    store.lock().unwrap().add_job(&retry, &rows).unwrap();
    run(&store, &retry, &mut host);
    let report = store.lock().unwrap().status(&retry.id).unwrap();
    assert_eq!((report.copied, report.existing), (0, 2));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
    fs::write(root.join("IMG_0001 (2).JPG"), b"edited by user").unwrap();
    let (retry, rows) = job(&root, &resources, true);
    store.lock().unwrap().add_job(&retry, &rows).unwrap();
    run(&store, &retry, &mut host);
    let report = store.lock().unwrap().status(&retry.id).unwrap();
    assert_eq!((report.copied, report.existing), (1, 1));
    assert_eq!(fs::read(root.join("IMG_0001 (4).JPG")).unwrap(), boat);
    assert_eq!(
        fs::read(root.join("IMG_0001 (2).JPG")).unwrap(),
        b"edited by user"
    );
}

#[test]
fn wrong_unknown_and_failed_lengths_are_distinct() {
    for fault in ["length", "unknown", "disconnect", "crash-stream"] {
        let temp = tempdir().unwrap();
        let root = temp.path().join("photos");
        fs::create_dir(&root).unwrap();
        let store = Mutex::new(Store::open(&temp.path().join("log.sqlite")).unwrap());
        let (mut host, resources) = start(fault);
        let resource = resources[0].clone();
        let (job, rows) = import::new_job(
            "fake".into(),
            &root,
            false,
            vec![("a".into(), vec![resource.clone()])],
        )
        .unwrap();
        store.lock().unwrap().add_job(&job, &rows).unwrap();
        run(&store, &job, &mut host);
        let report = store.lock().unwrap().status(&job.id).unwrap();
        if fault == "unknown" {
            assert_eq!((report.copied, report.unknown), (1, 1));
        } else {
            assert!(!root.join(&resource.name).exists());
            assert_eq!((report.copied, report.failed), (0, 1));
            if fault != "length" {
                assert_eq!(report.state, "interrupted");
            }
        }
    }
}

#[test]
fn crash_worker() {
    let Ok(root) = std::env::var("LUCIVEHO_CRASH_TEST") else {
        return;
    };
    let root = Path::new(&root);
    let state = std::env::var("LUCIVEHO_CRASH_STAGE").unwrap();
    let store = Mutex::new(Store::open(&root.join("log.sqlite")).unwrap());
    let (mut host, resources) = start("");
    let pair = resources
        .into_iter()
        .filter(|r| r.group.as_deref() == Some("p0"))
        .collect();
    let (job, rows) = import::new_job(
        "fake".into(),
        &root.join("photos"),
        false,
        vec![("p0".into(), pair)],
    )
    .unwrap();
    store.lock().unwrap().add_job(&job, &rows).unwrap();
    import::execute(
        &store,
        &job,
        &mut host,
        &AtomicU8::new(RUN),
        |point| {
            if matches!(
                (state.as_str(), point),
                ("writing", Checkpoint::Writing)
                    | ("prepared", Checkpoint::Prepared)
                    | ("published", Checkpoint::Published)
            ) {
                std::process::exit(86);
            }
            Ok(())
        },
        |_| {},
    )
    .unwrap();
    panic!("checkpoint was not reached");
}

#[test]
fn recovers_process_death_before_and_after_publication_of_pair() {
    for stage in ["writing", "prepared", "published"] {
        let temp = tempdir().unwrap();
        let root = temp.path().join("photos");
        fs::create_dir(&root).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_worker", "--nocapture"])
            .env("LUCIVEHO_CRASH_TEST", temp.path())
            .env("LUCIVEHO_CRASH_STAGE", stage)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(86));
        let store = Mutex::new(Store::open(&temp.path().join("log.sqlite")).unwrap());
        let job = store.lock().unwrap().recoverable().unwrap().unwrap();
        import::recover(&store, &job).unwrap();
        assert_eq!(
            store.lock().unwrap().status(&job.id).unwrap().copied,
            u32::from(stage == "published")
        );
        let (mut host, _) = start("");
        run(&store, &job, &mut host);
        let report = store.lock().unwrap().status(&job.id).unwrap();
        assert_eq!(
            (report.complete_items, report.copied, report.failed),
            (1, 2, 0)
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }
}

#[test]
fn simulated_full_disk_pauses_and_retries_only_pending_files() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("photos");
    fs::create_dir(&root).unwrap();
    let store = Mutex::new(Store::open(&temp.path().join("log.sqlite")).unwrap());
    let (mut host, resources) = start("");
    let (job, rows) = job(&root, &resources, false);
    store.lock().unwrap().add_job(&job, &rows).unwrap();
    let mut writes = 0;
    import::execute(
        &store,
        &job,
        &mut host,
        &AtomicU8::new(RUN),
        |point| {
            if point == Checkpoint::Writing {
                writes += 1;
                if writes == 2 {
                    return Err(io::Error::from(io::ErrorKind::StorageFull).into());
                }
            }
            Ok(())
        },
        |_| {},
    )
    .unwrap();
    let report = store.lock().unwrap().status(&job.id).unwrap();
    assert_eq!((report.state.as_str(), report.copied), ("paused", 1));
    run(&store, &job, &mut host);
    assert_eq!(store.lock().unwrap().status(&job.id).unwrap().copied, 2);
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}

struct Generated(u64);
impl Stream for Generated {
    fn begin(&mut self, _: &str) -> Result<()> {
        Ok(())
    }
    fn next(&mut self, out: &mut Vec<u8>) -> Result<bool> {
        let count = self.0.min(BLOCK as u64);
        self.0 -= count;
        out.resize(count as usize, 0);
        Ok(count != 0)
    }
    fn cancel(&mut self) {}
}

#[test]
fn retries_after_ten_disconnect_offsets_without_publishing_incomplete_files() {
    struct Disconnecting(Generated);
    impl Stream for Disconnecting {
        fn begin(&mut self, id: &str) -> Result<()> {
            self.0.begin(id)
        }

        fn next(&mut self, out: &mut Vec<u8>) -> Result<bool> {
            if self.0.next(out)? {
                Ok(true)
            } else {
                Err(luciveho_source::SourceError::new("disconnected", "test").into())
            }
        }

        fn cancel(&mut self) {
            self.0.cancel();
        }
    }

    let (_, resources) = start("");
    let length = 9 * BLOCK + 17;
    let expected = vec![0; length];
    let hash = format!("{:x}", Sha256::digest(&expected));
    let mut resource = resources.into_iter().find(|row| row.id == "p1").unwrap();
    resource.name = "control.jpg".into();
    resource.bytes = Some(length as u64);
    for offset in (0..10).map(|index| (index * BLOCK) as u64) {
        let directory = tempdir().unwrap();
        let destination = directory.path().join("copies");
        fs::create_dir(&destination).unwrap();
        let existing = destination.join(&resource.name);
        fs::write(&existing, b"existing photo").unwrap();
        let database = directory.path().join("journal.sqlite");
        let store = Mutex::new(Store::open(&database).unwrap());
        let (job, rows) = import::new_job(
            "fake-prism".into(),
            &destination,
            false,
            vec![(resource.id.clone(), vec![resource.clone()])],
        )
        .unwrap();
        store.lock().unwrap().add_job(&job, &rows).unwrap();
        run(&store, &job, &mut Disconnecting(Generated(offset)));
        let interrupted = store.lock().unwrap().status(&job.id).unwrap();
        assert_eq!(
            (interrupted.state.as_str(), interrupted.copied),
            ("interrupted", 0)
        );
        assert_eq!(fs::read(&existing).unwrap(), b"existing photo");
        assert!(!destination.join("control (2).jpg").exists());
        for entry in fs::read_dir(&destination).unwrap() {
            let path = entry.unwrap().path();
            assert!(path == existing || path.extension().is_some_and(|ext| ext == "part"));
        }
        drop(store);

        let store = Mutex::new(Store::open(&database).unwrap());
        import::recover(&store, &job).unwrap();
        run(&store, &job, &mut Generated(length as u64));
        let committed = store.lock().unwrap().files(&job.id).unwrap().remove(0);
        assert_eq!(committed.state, "committed");
        assert_eq!(committed.hash.as_deref(), Some(hash.as_str()));
        assert_eq!(
            fs::read(destination.join("control (2).jpg")).unwrap(),
            expected
        );
        assert_eq!(fs::read(existing).unwrap(), b"existing photo");
        assert_eq!(fs::read_dir(&destination).unwrap().count(), 2);
    }
}

#[test]
fn counts_over_four_gibibytes_with_one_reusable_buffer() {
    let length = 4 * (1u64 << 30) + 71;
    let mut generated = Generated(length);
    let mut max = 0;
    let count = import::count_stream(
        &mut generated,
        &mut io::sink(),
        u64::MAX,
        &AtomicU8::new(RUN),
        |bytes| max = max.max(bytes.len()),
    )
    .unwrap();
    assert_eq!(count, length);
    assert_eq!(max, BLOCK);
}

#[test]
fn pause_finishes_started_file_and_cancel_preserves_unknown_part() {
    struct Pausing<'a> {
        host: &'a mut DeviceHost,
        control: &'a AtomicU8,
    }
    impl Stream for Pausing<'_> {
        fn begin(&mut self, id: &str) -> Result<()> {
            self.host.begin(id)
        }
        fn next(&mut self, data: &mut Vec<u8>) -> Result<bool> {
            let more = self.host.next(data)?;
            if more {
                self.control
                    .store(import::PAUSE, std::sync::atomic::Ordering::Release);
            }
            Ok(more)
        }
        fn cancel(&mut self) {
            self.host.cancel();
        }
    }
    let temp = tempdir().unwrap();
    let root = temp.path().join("photos");
    fs::create_dir(&root).unwrap();
    let store = Mutex::new(Store::open(&temp.path().join("log.sqlite")).unwrap());
    let (mut host, resources) = start("");
    let (job, rows) = job(&root, &resources, false);
    store.lock().unwrap().add_job(&job, &rows).unwrap();
    let control = AtomicU8::new(RUN);
    import::execute(
        &store,
        &job,
        &mut Pausing {
            host: &mut host,
            control: &control,
        },
        &control,
        |_| Ok(()),
        |_| {},
    )
    .unwrap();
    let status = store.lock().unwrap().status(&job.id).unwrap();
    assert_eq!((status.state.as_str(), status.copied), ("paused", 1));
    let path = Path::new(&job.folder).join(".luciveho-89e698a7-0108-4ed1-a109-d6bc358896ac.part");
    fs::write(&path, b"user's file").unwrap();
    let mut row = store.lock().unwrap().files(&job.id).unwrap().remove(1);
    row.temp = Some(path.to_str().unwrap().into());
    row.temp_owner = Some("different file".into());
    store.lock().unwrap().put_file(&job.id, &row).unwrap();
    import::discard(&store, &job).unwrap();
    assert_eq!(fs::read(path).unwrap(), b"user's file");
    assert_eq!(store.lock().unwrap().status(&job.id).unwrap().copied, 1);
}

#[test]
fn repeated_device_read_faults_interrupt_without_failing_the_remaining_queue() {
    #[derive(Default)]
    struct Faults(usize);
    impl Stream for Faults {
        fn begin(&mut self, _: &str) -> Result<()> {
            self.0 += 1;
            Err(luciveho_source::SourceError::new("readFault", "short USB transfer").into())
        }
        fn next(&mut self, _: &mut Vec<u8>) -> Result<bool> {
            unreachable!("no read after failed open")
        }
        fn cancel(&mut self) {}
    }

    let temp = tempdir().unwrap();
    let root = temp.path().join("photos");
    fs::create_dir(&root).unwrap();
    let store = Mutex::new(Store::open(&temp.path().join("log.sqlite")).unwrap());
    let (_host, resources) = start("");
    let (job, rows) = import::new_job(
        "fake-prism".into(),
        &root,
        false,
        resources
            .into_iter()
            .take(4)
            .map(|r| (r.id.clone(), vec![r]))
            .collect(),
    )
    .unwrap();
    store.lock().unwrap().add_job(&job, &rows).unwrap();
    let mut faults = Faults::default();
    run(&store, &job, &mut faults);

    let store = store.lock().unwrap();
    let result = store.status(&job.id).unwrap();
    assert_eq!(
        (result.state.as_str(), result.copied, result.failed),
        ("interrupted", 0, 3)
    );
    assert_eq!(faults.0, 6);
    assert_eq!(
        store
            .files(&job.id)
            .unwrap()
            .iter()
            .filter(|row| row.state == "pending")
            .count(),
        1
    );
}

#[test]
fn busy_resource_restarts_once_without_publishing_a_partial_copy() {
    struct Busy<'a> {
        host: &'a mut DeviceHost,
        block: usize,
        error_sent: bool,
        opened: Vec<String>,
    }
    impl Stream for Busy<'_> {
        fn begin(&mut self, id: &str) -> Result<()> {
            self.opened.push(id.to_owned());
            self.block = 0;
            self.host.begin(id)
        }

        fn next(&mut self, out: &mut Vec<u8>) -> Result<bool> {
            self.block += 1;
            if self.block == 2 && !self.error_sent {
                self.error_sent = true;
                return Err(luciveho_source::SourceError::new("busy", "test").into());
            }
            self.host.next(out)
        }

        fn cancel(&mut self) {
            self.host.cancel();
        }
    }

    let dir = tempdir().unwrap();
    let dest = dir.path().join("copies");
    fs::create_dir(&dest).unwrap();
    let store = Mutex::new(Store::open(&dir.path().join("journal.sqlite")).unwrap());
    let (mut host, resources) = start("");
    let (job, rows) = job(&dest, &resources, false);
    store.lock().unwrap().add_job(&job, &rows).unwrap();
    let mut source = Busy {
        host: &mut host,
        block: 0,
        error_sent: false,
        opened: vec![],
    };
    run(&store, &job, &mut source);
    assert_eq!(source.opened, ["p1", "p1", "p2"]);
    assert_eq!(store.lock().unwrap().status(&job.id).unwrap().copied, 2);
    assert_eq!(
        fs::read(dest.join(&rows[0].name)).unwrap(),
        fs::read(fixture_root().join("mockups/assets/media/124.jpg")).unwrap()
    );
    assert_eq!(fs::read_dir(dest).unwrap().count(), 2);
}
