//! Local gateway: hermetic git with every read pinned to one range.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::contracts::{DiffSource, FileSnapshot, PinnedRange, SearchHit};
use crate::error::DtError;

use super::PrGateway;

pub(crate) const HERMETIC: [&str; 18] = [
    "-c",
    "color.ui=never",
    "-c",
    "core.quotePath=false",
    "-c",
    "diff.noprefix=false",
    "-c",
    "diff.srcPrefix=a/",
    "-c",
    "diff.dstPrefix=b/",
    "-c",
    "grep.patternType=basic",
    "-c",
    "grep.ignoreCase=false",
    "-c",
    "grep.column=false",
    "-c",
    "grep.fullName=false",
];

pub(crate) fn hermetic_git(cwd: &Path) -> Command {
    let mut command = Command::new("git");
    command.args(HERMETIC).current_dir(cwd);
    for (key, _value) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            command.env_remove(&key);
        }
    }
    command
}

pub struct LocalGateway {
    root: PathBuf,
    range: PinnedRange,
    diff: DiffSource,
    tracked: BTreeSet<String>,
}

impl LocalGateway {
    pub fn open(base: &str) -> Result<Self, DtError> {
        let cwd = std::env::current_dir()
            .map_err(|err| DtError::Git(format!("cannot read the working directory: {err}")))?;
        Self::open_at(&cwd, base)
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn checkout_label(&self) -> String {
        self.root.file_name().map_or_else(
            || "_".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub fn open_at(start: &Path, base: &str) -> Result<Self, DtError> {
        let root = toplevel(start)?;
        let head = run_git(&root, &["rev-parse", "HEAD"])?
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        let merge_base = run_git(&root, &["merge-base", "--", base, "HEAD"])?
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        if head.is_empty() || merge_base.is_empty() {
            return Err(DtError::Git(
                "could not resolve the pinned range".to_owned(),
            ));
        }
        let diff = run_git(
            &root,
            &[
                "diff",
                "--no-renames",
                "--no-ext-diff",
                "--no-textconv",
                &merge_base,
                &head,
            ],
        )?;
        let tracked = run_git(&root, &["ls-tree", "-r", "--name-only", &head])?
            .lines()
            .map(str::to_owned)
            .collect();
        Ok(Self {
            root,
            range: PinnedRange {
                base_sha: merge_base,
                head_sha: head,
            },
            diff: DiffSource::Unified(diff),
            tracked,
        })
    }

    pub fn open_head(start: &Path) -> Result<Self, DtError> {
        let root = toplevel(start)?;
        let head = run_git(&root, &["rev-parse", "HEAD"])?
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        if head.is_empty() {
            return Err(DtError::Git("could not resolve the head commit".to_owned()));
        }
        Ok(Self {
            range: PinnedRange {
                base_sha: head.clone(),
                head_sha: head,
            },
            root,
            diff: DiffSource::Unified(String::new()),
            tracked: std::collections::BTreeSet::new(),
        })
    }
}

impl PrGateway for LocalGateway {
    fn pinned_range(&self) -> PinnedRange {
        self.range.clone()
    }

    fn diff(&self) -> DiffSource {
        self.diff.clone()
    }

    fn read_file_at_head(&self, path: &str) -> Result<FileSnapshot, DtError> {
        self.read_blob(&self.range.head_sha, path)
    }

    fn read_file_at_base(&self, path: &str) -> Result<FileSnapshot, DtError> {
        self.read_blob(&self.range.base_sha, path)
    }

    fn list_files_at_head(&self) -> Result<Vec<String>, DtError> {
        let listing = run_git(
            &self.root,
            &["ls-tree", "-r", "--name-only", &self.range.head_sha],
        )?;
        Ok(listing.lines().map(str::to_owned).collect())
    }

    fn check_ignore(&self, path: &str) -> Result<bool, DtError> {
        let output = hermetic_git(&self.root)
            .args(["check-ignore", "-q", "--", path])
            .output()
            .map_err(|err| DtError::Git(format!("could not run git: {err}")))?;
        let ignored = matches!(output.status.code(), Some(0));
        if !ignored && !matches!(output.status.code(), Some(1)) {
            tracing::warn!(
                target: "difftrace::gateway",
                path = %path,
                "git check-ignore exited abnormally; treating the path as not ignored"
            );
        }
        Ok(ignored)
    }

    fn untracked_files(&self) -> Result<Vec<String>, DtError> {
        const UNTRACKED_CAP: usize = 200;
        let status = run_git(&self.root, &["status", "--porcelain", "-uall"])?;
        let mut files: Vec<String> = status
            .lines()
            .filter_map(|line| line.strip_prefix("?? "))
            .map(str::to_owned)
            .collect();
        files.sort();
        files.dedup();
        files.truncate(UNTRACKED_CAP);
        Ok(files)
    }

    fn search_at_head(&self, pattern: &str, cap: usize) -> Result<Vec<SearchHit>, DtError> {
        self.grep_at(&self.range.head_sha, pattern, cap)
    }

    fn search_at_base(&self, pattern: &str, cap: usize) -> Result<Vec<SearchHit>, DtError> {
        self.grep_at(&self.range.base_sha, pattern, cap)
    }
}

impl LocalGateway {
    fn read_blob(&self, sha: &str, path: &str) -> Result<FileSnapshot, DtError> {
        let at = format!("{sha}:{path}");
        let output = hermetic_git(&self.root)
            .args(["cat-file", "blob", &at])
            .output()
            .map_err(|err| DtError::Git(format!("could not run git: {err}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(DtError::Gateway(format!(
                "no file {path:?} at {sha}: {stderr}"
            )));
        }
        let content = String::from_utf8_lossy(&output.stdout).into_owned();
        Ok(FileSnapshot {
            path: path.to_owned(),
            content,
        })
    }

    fn grep_at(&self, sha: &str, pattern: &str, cap: usize) -> Result<Vec<SearchHit>, DtError> {
        let output = hermetic_git(&self.root)
            .args(["grep", "-n", "-I", "-e", pattern, sha])
            .output()
            .map_err(|err| DtError::Git(format!("could not run git: {err}")))?;
        let status = output.status.code().unwrap_or(2);
        if status >= 2 {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(DtError::Gateway(format!(
                "search pattern {pattern:?} failed: {stderr}"
            )));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut hits: Vec<SearchHit> = stdout
            .lines()
            .filter_map(|line| parse_hit(line, sha, &self.tracked))
            .collect();
        hits.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        hits.truncate(cap);
        Ok(hits)
    }
}

fn toplevel(start: &Path) -> Result<PathBuf, DtError> {
    let text = run_git(start, &["rev-parse", "--show-toplevel"])?;
    let line = text.lines().next().unwrap_or_default().trim().to_owned();
    if line.is_empty() {
        return Err(DtError::Git("not inside a git repository".to_owned()));
    }
    Ok(PathBuf::from(line))
}

fn run_git(cwd: &Path, args: &[&str]) -> Result<String, DtError> {
    let output = hermetic_git(cwd)
        .args(args)
        .output()
        .map_err(|err| DtError::Git(format!("could not run git: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(DtError::Git(format!(
            "git {} failed: {stderr}",
            args.first().copied().unwrap_or_default()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parse_hit(line: &str, sha: &str, tracked: &BTreeSet<String>) -> Option<SearchHit> {
    let rest = line.strip_prefix(sha)?.strip_prefix(':')?;
    let parts: Vec<&str> = rest.split(':').collect();
    let is_number =
        |segment: &str| !segment.is_empty() && segment.bytes().all(|byte| byte.is_ascii_digit());
    let anchor_at = |index: usize| -> Option<SearchHit> {
        Some(SearchHit {
            file: parts.get(..index).map(|head| head.join(":"))?,
            line: parts
                .get(index)
                .and_then(|segment| segment.parse::<u32>().ok())?,
            text: parts
                .get(index.saturating_add(1)..)
                .map(|tail| tail.join(":"))?,
        })
    };
    let mut unverified: Option<SearchHit> = None;
    for index in 1..parts.len() {
        let digits = is_number(parts.get(index).copied().unwrap_or_default());
        if !digits || parts.get(index.saturating_add(1)).is_none() {
            continue;
        }
        let Some(hit) = anchor_at(index) else {
            continue;
        };
        if hit.file.is_empty() {
            continue;
        }
        if tracked.contains(&hit.file) {
            return Some(hit);
        }
        if unverified.is_none() {
            unverified = Some(hit);
        }
    }
    unverified
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> Result<PathBuf, DtError> {
        let dir =
            std::env::temp_dir().join(format!("difftrace-gateway-{}-{name}", std::process::id()));
        let _unused = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|err| DtError::Git(err.to_string()))?;
        run_git(&dir, &["init", "-b", "main"])?;
        Ok(dir)
    }

    fn commit(dir: &Path, files: &[(&str, &str)], message: &str) -> Result<String, DtError> {
        for (path, body) in files {
            let file = dir.join(path);
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(|err| DtError::Git(err.to_string()))?;
            }
            std::fs::write(&file, body).map_err(|err| DtError::Git(err.to_string()))?;
        }
        run_git(dir, &["add", "-A"])?;
        run_git(
            dir,
            &[
                "-c",
                "user.email=difftrace@example.invalid",
                "-c",
                "user.name=difftrace",
                "commit",
                "-m",
                message,
            ],
        )?;
        Ok(run_git(dir, &["rev-parse", "HEAD"])?
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned())
    }

    #[test]
    fn a_textconv_diff_driver_cannot_reshape_the_pinned_diff() -> Result<(), DtError> {
        let dir = scratch("textconv")?;
        commit(&dir, &[("Cargo.lock", "one = 1\n")], "base")?;
        run_git(&dir, &["checkout", "-q", "-b", "review"])?;
        commit(&dir, &[("Cargo.lock", "one = 2\n")], "head")?;
        std::fs::write(dir.join(".gitattributes"), "Cargo.lock diff=lock\n")
            .map_err(|err| DtError::Git(err.to_string()))?;
        run_git(&dir, &["add", ".gitattributes"])?;
        run_git(
            &dir,
            &[
                "-c",
                "user.email=difftrace@example.invalid",
                "-c",
                "user.name=difftrace",
                "commit",
                "-m",
                "attributes",
            ],
        )?;
        run_git(
            &dir,
            &["config", "diff.lock.textconv", "sed s/one/INJECTED/"],
        )?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let DiffSource::Unified(text) = gateway.diff();
        assert!(
            text.contains("-one = 1") && text.contains("+one = 2"),
            "the authority diff shows raw bytes, never a textconv rewrite: {text}"
        );
        assert!(
            !text.contains("INJECTED"),
            "a configured diff driver cannot inject hunks into the review authority"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn a_commit_after_open_does_not_change_the_reviewed_diff() -> Result<(), DtError> {
        let dir = scratch("pin")?;
        commit(&dir, &[("src/lib.rs", "fn one() {}\n")], "base")?;
        commit(
            &dir,
            &[("src/lib.rs", "fn one() {}\nfn two() {}\n")],
            "head",
        )?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let pinned = gateway.pinned_range();
        let before = gateway.diff();
        commit(
            &dir,
            &[("src/lib.rs", "fn one() {}\nfn two() {}\nfn three() {}\n")],
            "late",
        )?;
        assert_eq!(
            gateway.pinned_range(),
            pinned,
            "the pin never moves after open"
        );
        assert_eq!(
            gateway.diff(),
            before,
            "the diff is frozen at the pin despite later commits"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn reads_from_a_subdirectory_still_pin_the_repo_root() -> Result<(), DtError> {
        let dir = scratch("subdir")?;
        commit(
            &dir,
            &[
                ("src/deep/inner.rs", "fn deep() {}\n"),
                ("root.rs", "fn root() {}\n"),
            ],
            "seed",
        )?;
        let start = dir.join("src").join("deep");
        let gateway = LocalGateway::open_at(&start, "main")?;
        assert_eq!(
            gateway.read_file_at_head("root.rs")?.content,
            "fn root() {}\n",
            "paths stay repo-relative from any starting directory"
        );
        assert_eq!(
            gateway.list_files_at_head()?,
            vec!["root.rs".to_owned(), "src/deep/inner.rs".to_owned()],
            "listing runs at the repo root, not the starting subtree"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn the_pin_is_the_merge_base_not_the_base_tip() -> Result<(), DtError> {
        let dir = scratch("diverge")?;
        let base = commit(&dir, &[("lib.rs", "fn base() {}\n")], "base")?;
        run_git(&dir, &["checkout", "-b", "topic"])?;
        let head = commit(&dir, &[("topic.rs", "fn topic() {}\n")], "topic work")?;
        run_git(&dir, &["checkout", "main"])?;
        commit(
            &dir,
            &[("main_only.rs", "fn main_only() {}\n")],
            "base moved on",
        )?;
        run_git(&dir, &["checkout", "topic"])?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let range = gateway.pinned_range();
        assert_eq!(
            range.base_sha, base,
            "the pin is the merge base, not the base tip"
        );
        assert_eq!(range.head_sha, head);
        let DiffSource::Unified(diff) = gateway.diff();
        assert!(
            diff.contains("topic.rs"),
            "the pinned diff carries head-side work"
        );
        assert!(
            !diff.contains("main_only.rs"),
            "post-merge-base base work stays outside the pin"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn reading_a_missing_file_errors_naming_the_path() -> Result<(), DtError> {
        let dir = scratch("missing")?;
        commit(&dir, &[("real.rs", "fn real() {}\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let outcome = gateway.read_file_at_head("ghost.rs");
        assert!(
            outcome.is_err_and(|err| err.to_string().contains("ghost.rs")),
            "the error names the missing path"
        );
        assert_eq!(
            gateway.read_file_at_head("real.rs")?.content,
            "fn real() {}\n"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn listing_names_tracked_files_at_head_only() -> Result<(), DtError> {
        let dir = scratch("list")?;
        commit(&dir, &[("a.rs", "one\n"), ("nested/b.rs", "two\n")], "seed")?;
        std::fs::write(dir.join("untracked.rs"), "three\n")
            .map_err(|err| DtError::Git(err.to_string()))?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        assert_eq!(
            gateway.list_files_at_head()?,
            vec!["a.rs".to_owned(), "nested/b.rs".to_owned()],
            "listing is the sorted tracked set at head; worktree noise stays out"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn opening_outside_a_repository_errors() -> Result<(), DtError> {
        let dir =
            std::env::temp_dir().join(format!("difftrace-gateway-{}-norepo", std::process::id()));
        let _unused = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|err| DtError::Git(err.to_string()))?;
        let outside = LocalGateway::open_at(&dir, "main");
        assert!(
            outside.is_err_and(|err| err.to_string().contains("not a git repository")),
            "opening outside a repository is a git error"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        let repo = scratch("badbase")?;
        commit(&repo, &[("a.rs", "one\n")], "seed")?;
        let bad = LocalGateway::open_at(&repo, "no-such-branch");
        assert!(
            bad.is_err_and(|err| err.to_string().contains("merge-base")),
            "an unresolvable base names the failing operation"
        );
        let _unused = std::fs::remove_dir_all(&repo);
        Ok(())
    }

    #[test]
    fn empty_diffs_and_no_match_searches_read_as_empty() -> Result<(), DtError> {
        let dir = scratch("empty")?;
        commit(&dir, &[("a.rs", "fn a() {}\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let DiffSource::Unified(diff) = gateway.diff();
        assert!(
            diff.trim().is_empty(),
            "a head at the merge base reviews nothing"
        );
        assert!(
            gateway.search_at_head("zzz_no_such_token", 10)?.is_empty(),
            "no matches read as an empty search"
        );
        let bad = gateway.search_at_head("[unclosed", 10);
        assert!(
            bad.is_err_and(|err| err.to_string().contains("search pattern")),
            "a broken pattern is an error, never a silent clean search"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn hostile_diff_prefixes_cannot_rekey_the_reviewed_files() -> Result<(), DtError> {
        let dir = scratch("hostile-prefix")?;
        commit(&dir, &[("src/lib.rs", "fn one() {}\n")], "base")?;
        run_git(&dir, &["checkout", "-q", "-b", "review"])?;
        commit(
            &dir,
            &[("src/lib.rs", "fn one() {}\nfn two() {}\n")],
            "head",
        )?;
        run_git(&dir, &["config", "diff.srcPrefix", "X/"])?;
        run_git(&dir, &["config", "diff.dstPrefix", "Y/"])?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let DiffSource::Unified(text) = gateway.diff();
        assert!(
            text.contains("+++ b/src/lib.rs") && !text.contains("Y/src/lib.rs"),
            "the pinned diff keeps a// b/ prefixes under hostile diff.*Prefix config: {text}"
        );
        let index = crate::diff::DiffIndex::parse(&text).map_err(DtError::Git)?;
        assert!(
            index.files().contains(&"src/lib.rs"),
            "every file key stays b/-stripped: {:?}",
            index.files()
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn hostile_git_config_cannot_flip_search_semantics() -> Result<(), DtError> {
        let dir = scratch("hostile-config")?;
        commit(&dir, &[("lib.rs", "fn target() {}\n")], "seed")?;
        run_git(&dir, &["config", "grep.patternType", "fixed"])?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let broken = gateway.search_at_head("[unclosed", 10);
        assert!(
            broken.is_err_and(|err| err.to_string().contains("search pattern")),
            "under a hostile fixed patternType a broken pattern still errors, never a literal no-match"
        );
        run_git(&dir, &["config", "grep.patternType", "extended"])?;
        let hits = gateway.search_at_head("fn target(", 10)?;
        assert!(
            hits.first()
                .is_some_and(|hit| hit.file == "lib.rs" && hit.line == 1),
            "a literal-paren pattern still matches with grep.patternType=extended set repo-locally"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn search_results_are_sorted_and_capped() -> Result<(), DtError> {
        let dir = scratch("grep")?;
        commit(
            &dir,
            &[
                ("z.rs", "needle here\nplain\nneedle again\n"),
                ("a.rs", "needle one\nneedle two\n"),
                ("b.txt", "no match at all\n"),
            ],
            "seeds",
        )?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let hits = gateway.search_at_head("needle", 3)?;
        let summary = hits
            .iter()
            .map(|hit| format!("{}:{}", hit.file, hit.line))
            .collect::<Vec<_>>();
        assert_eq!(
            summary,
            vec![
                "a.rs:1".to_owned(),
                "a.rs:2".to_owned(),
                "z.rs:1".to_owned()
            ],
            "hits sort by file then line and the cap drops the tail"
        );
        assert!(
            hits.first()
                .is_some_and(|hit| hit.text.contains("needle one")),
            "the hit carries the matching line's text"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn directory_paths_error_instead_of_reading_tree_listings() -> Result<(), DtError> {
        let dir = scratch("tree")?;
        commit(&dir, &[("src/a.rs", "fn a() {}\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        for path in ["", "src"] {
            let outcome = gateway.read_file_at_head(path);
            assert!(
                outcome.is_err_and(|err| err.to_string().contains(path)),
                "an empty or directory path is an error, not tree text read as content"
            );
        }
        assert_eq!(
            gateway.read_file_at_head("src/a.rs")?.content,
            "fn a() {}\n"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn hits_in_files_with_colons_in_their_names_survive_parsing() -> Result<(), DtError> {
        let dir = scratch("colon")?;
        commit(&dir, &[("we:ird.rs", "needle colon\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let hits = gateway.search_at_head("needle", 10)?;
        let summary = hits
            .iter()
            .map(|hit| format!("{}:{}", hit.file, hit.line))
            .collect::<Vec<_>>();
        assert_eq!(
            summary,
            vec!["we:ird.rs:1".to_owned()],
            "a colon in the file name does not silently drop the hit"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn a_digit_only_name_chunk_is_not_the_line_number() -> Result<(), DtError> {
        let dir = scratch("digit-name")?;
        commit(&dir, &[("x:007:y.rs", "needle digits\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let hits = gateway.search_at_head("needle", 10)?;
        let hit = hits
            .first()
            .ok_or_else(|| DtError::Git("the hit must survive parsing".to_owned()))?;
        assert_eq!(
            (hit.file.as_str(), hit.line, hit.text.as_str()),
            ("x:007:y.rs", 1, "needle digits"),
            "the anchor is the last number with content after it, never a name chunk"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn numeric_match_text_does_not_steal_the_anchor() -> Result<(), DtError> {
        let dir = scratch("digit-text")?;
        commit(&dir, &[("a.rs", "count\n42\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let hits = gateway.search_at_head("42", 10)?;
        let hit = hits
            .first()
            .ok_or_else(|| DtError::Git("the hit must parse".to_owned()))?;
        assert_eq!(
            (hit.file.as_str(), hit.line, hit.text.as_str()),
            ("a.rs", 2, "42"),
            "a digit-only match line is content, not the line number"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn digit_colon_match_text_keeps_the_real_line_anchor() -> Result<(), DtError> {
        let dir = scratch("digit-pair-text")?;
        commit(&dir, &[("clock.rs", "start\n10:30\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let hits = gateway.search_at_head("10:30", 10)?;
        let hit = hits
            .first()
            .ok_or_else(|| DtError::Git("the hit must parse".to_owned()))?;
        assert_eq!(
            (hit.file.as_str(), hit.line, hit.text.as_str()),
            ("clock.rs", 2, "10:30"),
            "a time-shaped match line is content: the anchor stays on the tracked file's real line"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn a_flag_shaped_base_fails_as_a_revision_not_as_a_git_mode() -> Result<(), DtError> {
        let dir = scratch("dash-base")?;
        commit(&dir, &[("a.rs", "one\n")], "seed")?;
        let outcome = LocalGateway::open_at(&dir, "--all");
        assert!(
            outcome
                .is_err_and(|err| err.to_string().contains("merge-base")
                    && err.to_string().contains("--all")),
            "a leading-dash base reaches git as a value and errors naming it"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn a_dash_leading_pattern_searches_instead_of_parsing_as_flags() -> Result<(), DtError> {
        let dir = scratch("dash-pattern")?;
        commit(&dir, &[("f.txt", "marker\n-needle here\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let hits = gateway.search_at_head("-needle", 10)?;
        assert_eq!(
            hits.first().map(|hit| (hit.file.as_str(), hit.line)),
            Some(("f.txt", 2)),
            "the pattern is passed as a value, so a dash-leading expression still matches"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn a_failed_listing_errors_instead_of_reading_empty() -> Result<(), DtError> {
        let dir = scratch("deadobject")?;
        commit(&dir, &[("a.rs", "one\n")], "seed")?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let sha = gateway.pinned_range().head_sha;
        let first = sha
            .get(..2)
            .ok_or_else(|| DtError::Git("short sha".to_owned()))?;
        let rest = sha
            .get(2..)
            .ok_or_else(|| DtError::Git("short sha".to_owned()))?;
        let object = dir.join(".git").join("objects").join(first).join(rest);
        std::fs::remove_file(&object).map_err(|err| DtError::Git(err.to_string()))?;
        assert!(
            gateway.list_files_at_head().is_err(),
            "a failed listing must error, never read as an empty repository"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn a_base_read_returns_the_pinned_base_snapshot_not_head() -> Result<(), DtError> {
        let dir = scratch("base-read")?;
        commit(&dir, &[("src/a.rs", "fn base() {}\n")], "base")?;
        run_git(&dir, &["checkout", "-b", "topic"])?;
        commit(
            &dir,
            &[
                ("src/a.rs", "fn head() {}\n"),
                ("src/new.rs", "fn added_on_the_branch() {}\n"),
            ],
            "topic work",
        )?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        assert_eq!(
            gateway.read_file_at_base("src/a.rs")?.content,
            "fn base() {}\n",
            "the base read shows what the branch started from"
        );
        assert_eq!(
            gateway.read_file_at_head("src/a.rs")?.content,
            "fn head() {}\n",
            "the head read still shows the branch's version"
        );
        let missing = gateway.read_file_at_base("src/new.rs");
        assert!(
            matches!(missing, Err(DtError::Gateway(ref message)) if message.contains("src/new.rs")),
            "a file the branch added has no base snapshot: {missing:?}"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn base_and_head_search_separate_new_text_from_preexisting() -> Result<(), DtError> {
        let dir = scratch("base-search")?;
        commit(
            &dir,
            &[("src/legacy.rs", "// legacy_marker lives here\n")],
            "base",
        )?;
        run_git(&dir, &["checkout", "-b", "topic"])?;
        commit(
            &dir,
            &[
                ("src/fresh.rs", "// fresh_marker is new\n"),
                (
                    "src/gone.rs",
                    "// legacy_marker in a file the branch deletes\n",
                ),
            ],
            "add then delete",
        )?;
        run_git(&dir, &["rm", "-q", "src/gone.rs"])?;
        run_git(
            &dir,
            &[
                "-c",
                "user.email=difftrace@example.invalid",
                "-c",
                "user.name=difftrace",
                "commit",
                "-m",
                "delete",
            ],
        )?;
        let gateway = LocalGateway::open_at(&dir, "main")?;
        let base_hits = gateway.search_at_base("legacy_marker", 20)?;
        let base_files: Vec<&str> = base_hits.iter().map(|hit| hit.file.as_str()).collect();
        assert_eq!(
            base_files,
            vec!["src/legacy.rs"],
            "base search sees the pre-existing text and skips files head no longer tracks"
        );
        assert!(
            gateway.search_at_base("fresh_marker", 20)?.is_empty(),
            "text the branch introduced is absent at the base"
        );
        let head_files: Vec<String> = gateway
            .search_at_head("marker", 20)?
            .into_iter()
            .map(|hit| hit.file)
            .collect();
        assert_eq!(
            head_files,
            vec!["src/fresh.rs".to_owned(), "src/legacy.rs".to_owned()],
            "head search carries both sides of the differential"
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn the_default_base_reads_name_the_missing_local_gateway() {
        struct HeadOnly;
        impl PrGateway for HeadOnly {
            fn pinned_range(&self) -> PinnedRange {
                PinnedRange {
                    base_sha: "base".to_owned(),
                    head_sha: "head".to_owned(),
                }
            }
            fn diff(&self) -> DiffSource {
                DiffSource::Unified(String::new())
            }
            fn read_file_at_head(&self, path: &str) -> Result<FileSnapshot, DtError> {
                Ok(FileSnapshot {
                    path: path.to_owned(),
                    content: String::new(),
                })
            }
            fn list_files_at_head(&self) -> Result<Vec<String>, DtError> {
                Ok(Vec::new())
            }
            fn search_at_head(
                &self,
                _pattern: &str,
                _cap: usize,
            ) -> Result<Vec<SearchHit>, DtError> {
                Ok(Vec::new())
            }
        }
        let gateway = HeadOnly;
        assert!(
            matches!(gateway.read_file_at_base("src/a.rs"), Err(DtError::Gateway(ref m)) if m.contains("local gateway"))
        );
        assert!(
            matches!(gateway.search_at_base("fn x(", 5), Err(DtError::Gateway(ref m)) if m.contains("local gateway"))
        );
    }
}
