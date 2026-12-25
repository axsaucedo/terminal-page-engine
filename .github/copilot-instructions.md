# Working in page-engine

This repository is built by an autonomous run. The owner is not at the keyboard. Nobody will answer a question, so nothing here waits for one.

- **Keep it simple.** The simplest thing that works: no frameworks, no abstractions for a future nobody asked for. Fewer files and fewer lines win.
- **Read first.** `RUN.md` is the brief for the run. The design record is in `.github/adrs/001-page-engine/`: research, ADRs, plan, learnings. `DECISIONS.md` lists every choice made in the owner's place. `STATUS.md` is where the run reports.
- **Run id.** This run is `2026-12-24-page-engine`. Every commit body ends with the line `Run: 2026-12-24-page-engine`. Every worker brief states it.
- **Commit eagerly, in very small steps.** One logical change per commit, as soon as it works and its checks pass. Conventional subject (`feat:`, `fix:`, `test:`, `refactor:`, `docs:`, `chore:`, `build:`) and a body that says why and how it was verified. Never batch a session's work into one commit.
- **Branches.** Workers build in git worktrees under `.github/worktrees/<slug>` (gitignored), one branch each. The orchestrator merges into main with `git merge --no-ff` after the checks pass on the merged result, removes the worktree in the same step, and pushes main to origin.
- **Checks come before features.** A feature arrives with checks that fail before it and pass after. A check drives the real program from outside and looks at what it does across several steps. No tests of one function in isolation unless something must be pinned, and then the reason is in a comment.
- **Say where each expected answer comes from.** Every check names its source of truth: a real program run live, recorded real data, a published specification, or only our own rule. Prefer the first three. `make test` reports the count of each.
- **Prove the reference first.** Before relying on a reference program, show it is right in the cases you use, and record where it is wrong.
- **Never weaken, skip or delete a check to make it pass.** If you think one is wrong, say so in `DECISIONS.md` and leave it.
- **Holdouts.** `holdout/` holds checks written by a separate worker from the intents, not by the worker that builds the feature. A builder never reads or edits that folder, and the orchestrator runs it but never edits it. A held check that looks wrong goes into `DECISIONS.md` with what Chromium and Firefox return for the same page, and a holdout writer judges it and changes it or not.
- **Forbidden dependencies.** `FORBIDDEN.md` lists what may not be borrowed, so the run cannot import the hard part. `make lint` fails if one appears.
- **Count three things, not one.** Changes to the product, to its checks, and to records. `make count` prints them.
- **Decisions.** Where you would ask the owner, take the default the research page gives, or the simplest reversible choice, and add a line to `DECISIONS.md`: the question, what you chose, why, and how to undo it. If something truly cannot go on without him, write it under "Waiting on the owner" and carry on with everything else.
- **Learnings.** Append what surprised you, broke, or would change a decision to the current phase's file under `.github/adrs/001-page-engine/learnings/`, one dated line each.
- **phactory.** You run in a pane of ph, the owner's terminal multiplexer for agents. Run `ph skill` once and use ph to run long commands beside you and to start and wait for helpers where that fits. Whenever ph gets in your way, lacks something or surprises you, add a dated line to `PH-FEEDBACK.md`. That file is one of the things this run is for.
- **Machine safety.** Temp files go in `./tmp` (gitignored). Never touch the owner's ph daemon or `~/.ph`, his tmux, terminal, shell rc, editor config, agent settings, other repositories, or any real account or live service. No sudo. Do not install system packages; a missing tool is recorded under "Waiting on the owner". Stop every process you start.
- **No secrets on screen.** Never print or list environment variables, tokens, keychains or credential files. No `env`, `printenv`, `set` or `export -p`, and no dumping of variables by prefix. If you must know about one, test only whether it is set and never show its value.
- **Check a name before starting it.** Never start a program by a bare name before checking with `type NAME` that it is not the owner's alias or function for a real account or profile. One run opened his real notes profile that way.
- **Load limit.** The laptop is shared by eleven runs and overloaded. At most two workers at once, and two parallel jobs in the whole run, so a worker has one: one check script or one build at a time (`cargo build -j 1`), never two side by side, and never hundreds of short processes at once. Reference browsers start only through `suite/reference.py`, which keeps one Chromium and one Firefox for all scripts and lets one script use them at a time. Never call Playwright's `launch()`. Run the narrowest set that answers the question, and the full one once at the end. Treat a timeout in a check under this load as suspect, and run it again alone, before calling it a failure.
- **The look.** Everything this project draws on a screen follows phactory's purple neon, never a plain default: every screen, table, report, status line, picture and film. What should glow uses exactly `#b82cff`, or `#370d4d` for a ground, when `PH_PANE` is set, because ph's shader lights those two. Elsewhere it uses purple `#a870ff`, blue `#00b0ff` and hot pink `#ff5e87` on very dark purple, one turn in 56 cells. Amber `#fbb729`, green `#29c979` and red `#ff5c6c` mean blocked, done and error and nothing else. Things move in 200 ms, fast then settling: `1 - (1 - t)^4`. Lines are thin with round corners, and there is no blank row for its own sake. Output for a pipe and `--json` stays plain. The page itself keeps the colours a browser gives it. Python output goes through `suite/look.py`. Anything new that draws gets a `suite/look.py check`.
- **Holdouts come first.** The holdout checks of a phase are written before its builder starts. The holdout writer's open questions go back into the design, and the orchestrator answers them there before the build.
- **The real event comes first.** The first checks of a feature include the real thing: a real page, a real browser, a real key press in a real terminal. Generated cases come on top and never instead.
- **Never change directory**, not even in a subshell. Use full paths, `git -C` and `make -C`.
- **Writing.** Short plain sentences, present tense, no em-dashes, straight quotes, no hard-wrapped Markdown. Code comments say why, not what.

## Commands

Run everything through `make`; `make` alone lists the targets. The run adds `setup`, `build`, `run`, `test`, `lint` and `count` as it builds them.

## Agent instruction files

`.github/copilot-instructions.md` is the one real file. `CLAUDE.md` and `AGENTS.md` at the root are symlinks to it. Only ever edit the real file.
