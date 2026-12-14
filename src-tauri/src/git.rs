use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryContext {
    pub name: String,
    pub path: String,
    pub current_branch: Option<String>,
    pub is_dirty: bool,
}

pub fn inspect_repository(selected_path: &str) -> Result<RepositoryContext, String> {
    let selected_path = Path::new(selected_path);

    if !selected_path.is_dir() {
        return Err("Choose an existing folder.".into());
    }

    let root = git_stdout(selected_path, &["rev-parse", "--show-toplevel"])?;
    let root = PathBuf::from(root);
    let name = root
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Could not determine the repository name.".to_string())?
        .to_string();

    let branch_output = run_git(&root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let current_branch = if branch_output.status.success() {
        Some(stdout(&branch_output)?)
    } else if branch_output.status.code() == Some(1) {
        None
    } else {
        return Err(git_error(&branch_output));
    };

    let status = git_stdout(
        &root,
        &["status", "--porcelain=v1", "--untracked-files=normal"],
    )?;

    Ok(RepositoryContext {
        name,
        path: root.to_string_lossy().into_owned(),
        current_branch,
        is_dirty: !status.is_empty(),
    })
}

fn git_stdout(path: &Path, args: &[&str]) -> Result<String, String> {
    let output = run_git(path, args)?;

    if !output.status.success() {
        return Err(git_error(&output));
    }

    stdout(&output)
}

fn run_git(path: &Path, args: &[&str]) -> Result<Output, String> {
    Command::new("git")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .arg("--no-pager")
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", "core.hooksPath=/dev/null"])
        .arg("-C")
        .arg(path)
        .args(args)
        .output()
        .map_err(|error| format!("Could not run Git: {error}"))
}

fn stdout(output: &Output) -> Result<String, String> {
    String::from_utf8(output.stdout.clone())
        .map(|value| value.trim().to_string())
        .map_err(|_| "Git returned text that Clowers could not read.".into())
}

fn git_error(output: &Output) -> String {
    let message = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if message.is_empty() {
        "The selected folder is not a readable Git repository.".into()
    } else {
        message
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        process::Command,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::*;

    #[test]
    fn resolves_the_repository_root_and_reports_worktree_state() {
        let repository = temporary_directory("repository");
        let nested = repository.join("src").join("nested");
        fs::create_dir_all(&nested).unwrap();
        git(&repository, &["init", "--quiet"]);

        let clean = inspect_repository(nested.to_str().unwrap()).unwrap();
        assert_eq!(
            clean.path,
            repository.canonicalize().unwrap().to_string_lossy()
        );
        assert_eq!(
            clean.name,
            repository.file_name().unwrap().to_string_lossy()
        );
        assert!(clean.current_branch.is_some());
        assert!(!clean.is_dirty);

        fs::write(repository.join("README.md"), "# test\n").unwrap();

        let dirty = inspect_repository(repository.to_str().unwrap()).unwrap();
        assert!(dirty.is_dirty);

        fs::remove_dir_all(repository).unwrap();
    }

    #[test]
    fn rejects_a_folder_that_is_not_a_git_repository() {
        let folder = temporary_directory("not-a-repository");

        let error = inspect_repository(folder.to_str().unwrap()).unwrap_err();
        assert!(!error.is_empty());

        fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn inspection_does_not_execute_a_configured_fsmonitor_hook() {
        use std::os::unix::fs::PermissionsExt;

        let repository = temporary_directory("fsmonitor");
        let hook = repository.join("fsmonitor.sh");
        let marker = repository.join("fsmonitor-ran");
        git(&repository, &["init", "--quiet"]);
        fs::write(&hook, format!("#!/bin/sh\n: > \"{}\"\n", marker.display())).unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        git(
            &repository,
            &["config", "core.fsmonitor", hook.to_str().unwrap()],
        );

        inspect_repository(repository.to_str().unwrap()).unwrap();

        assert!(!marker.exists());
        fs::remove_dir_all(repository).unwrap();
    }

    fn git(path: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(path)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn temporary_directory(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("clowers-{label}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }
}
