//! Offline regression for the RustSec findings `cargo deny check` reported
//! against the committed `Cargo.lock` (CI run 43437479119, job 131926212507).
//!
//! `cargo deny` needs the network for the advisory database and the crates
//! index; this test pins the resolved floors so `cargo test --workspace`
//! catches a lockfile regression without it. Each floor quotes the
//! `patched` range of the advisory it enforces (RustSec advisory-db
//! 4ef2df8e). Advisories without any patched release are not listed here;
//! they are documented ignores in `deny.toml`.

use std::path::Path;

type Version = (u64, u64, u64);

/// A crate whose every locked version must lie in one of the `patched`
/// ranges (`[low, high)`, `high = None` unbounded) or be `unaffected`.
struct Floor {
    name: &'static str,
    advisories: &'static str,
    patched: &'static [(Version, Option<Version>)],
    unaffected: &'static [Version],
}

const FLOORS: &[Floor] = &[
    Floor {
        name: "pulldown-cmark",
        advisories: "RUSTSEC-2026-0414 (>= 0.13.5), RUSTSEC-2026-0433 (>= 0.13.6)",
        patched: &[((0, 13, 6), None)],
        unaffected: &[],
    },
    Floor {
        name: "rustls-webpki",
        advisories: "RUSTSEC-2026-0382 (>= 0.103.16, < 0.104.0-alpha.1)",
        patched: &[((0, 103, 16), Some((0, 104, 0)))],
        unaffected: &[],
    },
    Floor {
        name: "tokio",
        advisories: "RUSTSEC-2026-0386 (>= 1.51.6, < 1.52.0 or >= 1.53.3)",
        patched: &[((1, 51, 6), Some((1, 52, 0))), ((1, 53, 3), None)],
        unaffected: &[],
    },
    Floor {
        name: "webpki-roots",
        advisories: "RUSTSEC-2026-0381 (>= 1.0.10; 0.26.11 unaffected)",
        patched: &[((1, 0, 10), None)],
        unaffected: &[(0, 26, 11)],
    },
    Floor {
        name: "zip",
        advisories: "RUSTSEC-2026-0367/0368/0369/0429 (>= 9.0.0)",
        patched: &[((9, 0, 0), None)],
        unaffected: &[],
    },
];

/// Versions the crates.io index marks as yanked (`deny.toml` yanked = "deny").
const YANKED: &[(&str, Version)] = &[
    ("async-executor", (1, 14, 0)),
    ("clipboard-win", (5, 4, 0)),
    ("clipboard-win", (5, 4, 1)),
];

fn parse_version(text: &str) -> Version {
    let core = text.split(['-', '+']).next().unwrap_or(text);
    let mut parts = core.split('.').map(|part| part.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// `(name, version)` of every `[[package]]` in a `Cargo.lock`.
fn locked_packages(lock: &str) -> Vec<(String, String)> {
    let mut packages = Vec::new();
    let mut name: Option<String> = None;
    for line in lock.lines() {
        if line == "[[package]]" {
            name = None;
        } else if let Some(value) = line.strip_prefix("name = \"") {
            name = Some(value.trim_end_matches('"').to_string());
        } else if let Some(value) = line.strip_prefix("version = \"") {
            if let Some(name) = name.take() {
                packages.push((name, value.trim_end_matches('"').to_string()));
            }
        }
    }
    packages
}

/// Every lockfile entry that violates a floor or is a yanked version.
fn violations(lock: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (name, version) in locked_packages(lock) {
        let parsed = parse_version(&version);
        for floor in FLOORS.iter().filter(|floor| floor.name == name) {
            let patched = floor
                .patched
                .iter()
                .any(|(low, high)| parsed >= *low && high.is_none_or(|high| parsed < high));
            if !patched && !floor.unaffected.contains(&parsed) {
                found.push(format!("{name} {version}: {}", floor.advisories));
            }
        }
        if YANKED
            .iter()
            .any(|(yanked, at)| *yanked == name && *at == parsed)
        {
            found.push(format!("{name} {version}: yanked"));
        }
    }
    found
}

#[test]
fn committed_lockfile_meets_rustsec_patched_floors() {
    let lock_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.lock");
    let lock = std::fs::read_to_string(&lock_path)
        .unwrap_or_else(|error| panic!("read {}: {error}", lock_path.display()));
    assert!(
        locked_packages(&lock).iter().any(|(name, _)| name == "zip"),
        "the lockfile parser must see the workspace packages"
    );
    let found = violations(&lock);
    assert!(
        found.is_empty(),
        "lockfile security floor violations:\n{}",
        found.join("\n")
    );
}

/// Synthetic lockfile: the versions CI job 131926212507 rejected, plus
/// patched or unaffected neighbours that must pass.
const SYNTHETIC_LOCK: &str = r#"
[[package]]
name = "zip"
version = "2.6.1"

[[package]]
name = "zip"
version = "9.0.0"

[[package]]
name = "tokio"
version = "1.52.3"

[[package]]
name = "tokio"
version = "1.51.6"

[[package]]
name = "tokio"
version = "1.53.3"

[[package]]
name = "webpki-roots"
version = "0.26.11"

[[package]]
name = "webpki-roots"
version = "1.0.8"

[[package]]
name = "rustls-webpki"
version = "0.103.15"

[[package]]
name = "rustls-webpki"
version = "0.103.16"

[[package]]
name = "pulldown-cmark"
version = "0.13.5"

[[package]]
name = "async-executor"
version = "1.14.0"

[[package]]
name = "async-executor"
version = "1.14.1"

[[package]]
name = "clipboard-win"
version = "5.4.1"

[[package]]
name = "clipboard-win"
version = "5.4.3"
"#;

#[test]
fn floor_checker_flags_vulnerable_and_yanked_versions() {
    let found = violations(SYNTHETIC_LOCK);
    let flagged: Vec<&str> = found
        .iter()
        .map(|line| line.split(':').next().unwrap_or(""))
        .collect();
    assert_eq!(
        flagged,
        [
            "zip 2.6.1",
            "tokio 1.52.3",
            "webpki-roots 1.0.8",
            "rustls-webpki 0.103.15",
            "pulldown-cmark 0.13.5",
            "async-executor 1.14.0",
            "clipboard-win 5.4.1",
        ]
    );
}
