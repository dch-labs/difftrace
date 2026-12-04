# difftrace (rewrite in progress)

difftrace reviews a diff the way a careful senior engineer does: every
run produces a **coverage matrix** (region × aspect → clean / defect),
findings are exceptions confirmed by a quorum of independent judges or
by mechanical verification, and the verdict is assembled mechanically —
no model-written summary polishing results into facts.

**This branch is the rewrite.** The product surfaces arrive task by
task. Local mode is live end to end: `review` (and `--dry-run`),
`reject` / `suppress list|clear` (the owner's kill switch), and `reply`
(one-shot chat over the latest report — thread and PR targets arrive
with the hosted gateway); hosted mode is live:
`review --repo owner/name --pr N --actor <login>` (+ `GITHUB_TOKEN`, run
from a checkout of the PR head) posts one review per round — event
pairing plus inline comments on confirmed findings, re-raises replying
into their threads, resolutions when issues retire or are rejected —
with the standing verdict and cross-round state in one difftrace
comment edited in place; `--actor` authorizes the comment author
(collaborator write access or better) before anything runs. `state
show|reset` reads and clears the cross-round state; `eval run` drives
the parity harness (`make eval-parity`). Judges read with
`read_file_at_head`, `outline_at_head`, `read_file_at_base` and
`search_at_head`/`search_at_base`. What remains before 0.12.0: the
measured parity report and cutover, and the release cut. The exit-code contract is `0` clean, `1`
blocking findings, `2` infrastructure failure, `3` partial round; usage
errors (unknown flags, bad values) also exit `2`, labeled `usage error`
on stderr so a typo never reads as a broken environment.

- **v1** — the full first implementation with its README, config
  reference, and usage — lives on `master` and the release tags; the
  installed v1 binary keeps working.
- **What changed here** — see `CHANGELOG.md` (`[Unreleased —
  0.12.0-alpha.2]`).
- **Configuration** — layered: an explicit `--config` path (which must
  exist), else the first `.difftrace/config.toml` found walking up
  from the working directory (whole-file precedence over the global
  file), else `~/.difftrace/config.toml`, else defaults. The
  configuration tables (`[judges]`, `[aspects]`, `[tools]` incl.
  `[[tools.external]]`, `[oracle]`, `[ratelimit]`, `[review]`) declare
  every knob; unknown keys are rejected. Env overrides cover the
  flag-mirrored knobs (`DIFFTRACE_SCOPE`, `DIFFTRACE_SEVERITY`,
  `DIFFTRACE_JUDGES`, `DIFFTRACE_JUDGE`, `DIFFTRACE_FOCUS`,
  `DIFFTRACE_PASSES`, `DIFFTRACE_ORACLE`, `DIFFTRACE_REGION_RETRIES`,
  `DIFFTRACE_BUDGET_SECS`); secrets never live in config files — env
  or `~/.difftrace/env` only.
- **Eval** — the `eval/` package (golden set, mutation corpus, metrics
  runner) measures the v1 binary now and the rewrite later; its runner drives whatever v1
  binary you point it at (`--binary`, defaulting to PATH).

## Build and test

```
make ci        # fmt, check, clippy -D warnings, tests, docs
```

The eval targets (`eval-golden`, `eval-mutations`, `eval-baseline`,
`eval-run-v1`) live in the Makefile.
