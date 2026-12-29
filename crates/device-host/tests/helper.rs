#![cfg(feature = "fake-source")]

use luciveho_core::{device::DeviceHost, preview};
use luciveho_protocol::{Reply, Request};
use std::{path::Path, time::Duration};

fn spawn(fault: &str, milliseconds: u64) -> DeviceHost {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut device = DeviceHost::spawn(
        Path::new(env!("CARGO_BIN_EXE_luciveho-device")),
        &[
            ("LUCIVEHO_FIXTURES".into(), root.to_str().unwrap().into()),
            ("LUCIVEHO_FAULT".into(), fault.into()),
        ],
        Duration::from_millis(milliseconds),
    )
    .unwrap();
    let (Reply::Devices { devices }, _) = device.call(Request::Discover).unwrap() else {
        panic!("discover");
    };
    let (Reply::Opened { .. }, _) = device
        .call(Request::Open {
            id: devices[0].id.clone(),
        })
        .unwrap()
    else {
        panic!("open");
    };
    device
}

#[test]
fn paginates_previews_and_preserves_partial_last_block() {
    let mut host = spawn("short", 2_000);
    let (
        Reply::Page {
            resources, next, ..
        },
        _,
    ) = host
        .call(Request::Enumerate {
            cursor: 0,
            limit: 8,
        })
        .unwrap()
    else {
        panic!("page");
    };
    assert_eq!((resources.len(), next), (8, Some(8)));
    let item = &resources[0];
    let (Reply::Image, preview) = host
        .call(Request::Thumbnail {
            id: item.id.clone(),
            large: false,
        })
        .unwrap()
    else {
        panic!("preview");
    };
    assert!(preview.starts_with(&[0xff, 0xd8]));
    host.call(Request::BeginRead {
        id: item.id.clone(),
    })
    .unwrap();
    let mut count = 0u64;
    let mut last = 0;
    loop {
        match host.call(Request::NextBlock).unwrap() {
            (Reply::Block, bytes) => {
                last = bytes.len();
                count += last as u64;
            }
            (Reply::End, bytes) => {
                assert!(bytes.is_empty());
                break;
            }
            _ => panic!("read"),
        }
    }
    assert_eq!(Some(count), item.bytes);
    assert!((1..=113).contains(&last));
    host.call(Request::BeginRead {
        id: item.id.clone(),
    })
    .unwrap();
    host.call(Request::Cancel).unwrap();
    assert_eq!(host.call(Request::NextBlock).unwrap_err().code, "noStream");
}

#[test]
fn timeout_crash_and_new_session() {
    for (fault, code) in [("hang", "timeout"), ("crash", "disconnected")] {
        let mut host = spawn(fault, 500);
        let id = host.session();
        assert_eq!(
            host.call(Request::Enumerate {
                cursor: 0,
                limit: 8
            })
            .unwrap_err()
            .code,
            code
        );
        assert!(!host.healthy());
        let mut next = spawn("", 2_000);
        assert_ne!(id, next.session());
        assert!(
            next.call(Request::Enumerate {
                cursor: 0,
                limit: 8
            })
            .is_ok()
        );
    }
}

#[test]
fn explicit_original_reads_the_photo_instead_of_its_thumbnail() {
    let mut host = spawn("", 2_000);
    let (Reply::Page { resources, .. }, _) = host
        .call(Request::Enumerate {
            cursor: 0,
            limit: 8,
        })
        .unwrap()
    else {
        panic!("page");
    };
    let photo = resources
        .iter()
        .find(|resource| resource.id == "p1")
        .unwrap();
    let (Reply::Image, thumbnail) = host
        .call(Request::Thumbnail {
            id: photo.id.clone(),
            large: false,
        })
        .unwrap()
    else {
        panic!("thumbnail");
    };
    let original = preview::read_original(&mut host, photo).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mockups/assets/media/124.jpg");
    assert_eq!(original, std::fs::read(fixture).unwrap());
    assert_ne!(original, thumbnail);
    assert!(
        !preview::decode(&original, preview::ORIGINAL_VIEW_EDGE)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn sharper_tile_reads_only_photos_with_a_bounded_known_size() {
    let mut host = spawn("", 2_000);
    let (Reply::Page { resources, .. }, _) = host
        .call(Request::Enumerate {
            cursor: 0,
            limit: 8,
        })
        .unwrap()
    else {
        panic!("page");
    };
    let mut photo = resources
        .into_iter()
        .find(|resource| resource.id == "p1")
        .unwrap();
    let tile = preview::read_tile(&mut host, &photo).unwrap();
    assert!(
        !preview::decode(&tile, preview::SHARP_TILE_EDGE)
            .unwrap()
            .is_empty()
    );

    // The helper has no object under this id. A read attempt would return an error.
    photo.id = "missing".into();
    for bytes in [None, Some(8 * 1024 * 1024 + 1)] {
        photo.bytes = bytes;
        assert!(preview::read_tile(&mut host, &photo).unwrap().is_empty());
    }
}

#[test]
fn process_exit_without_end_is_read_failure() {
    let mut host = spawn("crash-stream", 2_000);
    host.call(Request::BeginRead { id: "p1".into() }).unwrap();
    assert!(matches!(
        host.call(Request::NextBlock).unwrap().0,
        Reply::Block
    ));
    assert_eq!(
        host.call(Request::NextBlock).unwrap_err().code,
        "disconnected"
    );
}

#[test]
fn response_from_other_session_or_previous_request_is_ignored() {
    let mut host = spawn("stale", 2_000);
    let (
        Reply::Page {
            resources, next, ..
        },
        body,
    ) = host
        .call(Request::Enumerate {
            cursor: 0,
            limit: 8,
        })
        .unwrap()
    else {
        panic!("received an obsolete response");
    };
    assert_eq!(resources.len(), 8);
    assert!(next.is_some());
    assert!(body.is_empty());
}
