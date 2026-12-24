use std::path::{Path, PathBuf};

/// Exact refusal message recovered from `desktop` `.rodata` (`src/folder_safety.rs`).
pub const HOME_CONTAINER_ERROR: &str = "Agent Brain cannot keep vaults in a folder that contains your home folder. Choose a folder inside your home directory instead.";

pub const ROOT_DELETE_ERROR: &str = "refusing to delete a filesystem root";

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn canonical_or_raw(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Validates that a candidate vault path or vaults root is not a filesystem root
/// and does not equal or contain the user's home directory.
pub fn validate_vault_location(candidate: &Path) -> Result<(), String> {
    let resolved = canonical_or_raw(candidate);

    if resolved.parent().is_none() {
        return Err(HOME_CONTAINER_ERROR.to_string());
    }

    if let Some(home) = home_dir() {
        let resolved_home = canonical_or_raw(&home);
        // Reject if candidate equals home or is an ancestor of home.
        if resolved == resolved_home || resolved_home.starts_with(&resolved) {
            return Err(HOME_CONTAINER_ERROR.to_string());
        }
    }

    Ok(())
}

/// Validates that a deletion target is not a filesystem root.
pub fn validate_delete_target(target: &Path) -> Result<(), String> {
    let resolved = canonical_or_raw(target);
    if resolved.parent().is_none() {
        return Err(ROOT_DELETE_ERROR.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn rejects_filesystem_root() {
        let err = validate_vault_location(Path::new("/")).unwrap_err();
        assert_eq!(err, HOME_CONTAINER_ERROR);
        assert_eq!(
            validate_delete_target(Path::new("/")).unwrap_err(),
            ROOT_DELETE_ERROR
        );
    }

    #[test]
    fn rejects_home_and_parent_of_home() {
        if let Some(home) = home_dir() {
            assert_eq!(
                validate_vault_location(&home).unwrap_err(),
                HOME_CONTAINER_ERROR
            );
            if let Some(parent) = home.parent() {
                assert_eq!(
                    validate_vault_location(parent).unwrap_err(),
                    HOME_CONTAINER_ERROR
                );
            }
        }
    }

    #[test]
    fn allows_temp_vault_directory() {
        let tmp = TempDir::new().unwrap();
        assert!(validate_vault_location(tmp.path()).is_ok());
        assert!(validate_delete_target(tmp.path()).is_ok());
    }
}
