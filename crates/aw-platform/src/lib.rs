//! Target-selected platform facade. Higher-level aw crates depend on this crate,
//! never directly on libc/Win32 for equivalent operating-system primitives.

#[cfg(unix)]
pub use aw_platform_unix::*;
#[cfg(windows)]
pub use aw_platform_win::*;

#[cfg(not(any(unix, windows)))]
compile_error!("aw currently supports Unix-family and Windows targets");

use std::path::Path;

/// Distinguish a rejected sweep from an unconfirmed target observation.
pub enum ScopeTermination {
    Signalled,
    NoTarget,
    Failed,
    Unconfirmed,
}

pub fn terminate_observed(scope: &mut DirectScope) -> ScopeTermination {
    #[cfg(unix)]
    let result = scope.terminate();
    #[cfg(windows)]
    let result = match scope.terminate_observed() {
        Ok(Ok(live)) => Ok(live),
        Ok(Err(_)) => return ScopeTermination::Unconfirmed,
        Err(error) => Err(error),
    };
    match result {
        Ok(true) => ScopeTermination::Signalled,
        Ok(false) => ScopeTermination::NoTarget,
        Err(_) => ScopeTermination::Failed,
    }
}

/// Resolve a trusted explicit executable or the first usable system default.
/// Do not search PATH, the working directory or replace a broken pin.
pub fn local_program<'a>(configured: Option<&'a Path>, defaults: &[&'a str]) -> Option<&'a Path> {
    fn executable(path: &Path) -> bool {
        if !path.is_absolute() {
            return false;
        }
        let Ok(metadata) = path.metadata() else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o111 == 0 {
                return false;
            }
        }
        metadata.is_file()
    }
    match configured {
        Some(path) => executable(path).then_some(path),
        None => defaults
            .iter()
            .copied()
            .map(Path::new)
            .find(|path| executable(path)),
    }
}

#[test]
fn local_program_only_tries_system_alternatives_without_a_pin() {
    let program = std::env::current_exe().unwrap();
    let missing = program.join("missing");
    let defaults = [missing.to_str().unwrap(), program.to_str().unwrap()];
    assert_eq!(local_program(None, &defaults), Some(program.as_path()));
    assert_eq!(local_program(Some(&missing), &defaults), None);
    assert_eq!(local_program(Some(Path::new("git")), &defaults), None);
    assert_eq!(local_program(Some(&program), &[]), Some(program.as_path()));
}

#[cfg(unix)]
pub fn system_bash() -> Option<&'static Path> {
    local_program(
        None,
        &[
            "/bin/bash",
            "/usr/bin/bash",
            "/run/current-system/sw/bin/bash",
        ],
    )
}
