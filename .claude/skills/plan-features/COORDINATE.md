# Coordinating linked ticket sessions

This session never works a ticket itself. It starts ticket sessions, merges their PRs and starts
the next ones. Never stop an app running on Daniel's computer.

The why of each step, and what every session needs to know (own worktrees, the merge loop, what
collides, checks under load, the build cache): `docs/coordination.md`. Work in your own worktree,
`.claude/worktrees/coord-<epic>`, never the main checkout.

## Workable ticket

Open, in an open epic, no `in progress` / `needs Daniel` / `blocked` label, and every
`Depends on` ticket closed. A dependency that is only in an open PR does not count. Bugs come
first, then epics in the order of `docs/tasks.md`.

## Start sessions

For every workable ticket at once, without asking Daniel first:

- `start_session` with initiation `user_asked`, context `fresh`, a worktree, title
  `#<n> <ticket title>`, and the prompt `/next-ticket <n>`.
- Before the calls: one bold line naming the batch and a `mark_chapter`.
- Never start two sessions for the same ticket. A ticket session stops once its PR is open with
  Auto-fix on and starts no sessions of its own.
- If the app refuses a start (this turn came from a session note or an event), propose the same
  session with initiation `own_initiative` instead and say so in one line.

## When a ticket session reports

Check the PR itself, not just the note.

1. **Ticket PR into the epic branch:** `bash scripts/coord-merge.sh epic/<n>-<slug> <pr>...` in
   the background. A PR that contains the epic tip merges at once; the others are merged with the
   tip and checked (`pnpm check:rust`, `pnpm check origin/epic/<n>-<slug>`). Merged: close its
   tickets by hand and remove `in progress`. Skipped for a conflict: one in generated files is
   settled by `pnpm generate`, never by hand; otherwise ask the worker to merge the tip in. Red:
   send the failure to that session with `SendMessage`.
   **Merged:** delete that session's worktree `target/` folder (Rust build cache, about 10–20 GB;
   third-party crates come back from the shared sccache). Before starting more Rust sessions,
   check `(Get-PSDrive C).Free` and keep at least 25 GB free.
2. **`WORLD_FORMAT_VERSION`:** several open PRs that bump it merge one at a time. After each,
   tell the next one which number to take.
3. **Questions:** a session asking about a rule goes to Daniel. Quote Daniel word for word when you
   forward the answer. Write the rule into its section file under `docs/context/` (a new
   term also into the index `CONTEXT.md`) on the epic branch.
4. **Next tickets:** after each merge, look for tickets that just became workable and start them.
5. **Epic done:** when an epic's last ticket is merged, merge `origin/dev` into the epic branch
   locally and run `pnpm test:slow` (the slow NPC runs without the year runs, about 8 min; ADR
   0040). Beside it run `pnpm test:browser` (the main flows in a real browser, a few minutes; ADR
   0048; a failure keeps its screenshots under `.browser-test/`). Then run `/code-review` on
   `git diff origin/dev...epic/<n>-<slug>` at the default level (never `max` or `ultra` unless
   Daniel asks; ADR 0048). A confirmed bug: start one session with the finding as its brief, its
   PR into the epic branch, merged as any ticket's before going on. A finding that needs a rule
   goes to Daniel; wait for the answer only if the code would otherwise do something
   `docs/context/` does not say. Green and fixed: open one PR `epic/<n>-…` → `dev` with
   `Closes #<epic>`, every other finding under "Review: not fixed" in its body (one line each; a
   bug older than the epic also as a `bug` issue), merge it without waiting for CI, then close
   the epic by hand. The year and season runs (`pnpm test:year`) are no gate: they run each
   night on `dev`.
6. **Bug PR into `dev`:** merge it after the local checks and close the bug with a comment naming
   the PR.

## Don't

- poll CI or sessions (the app wakes you when a session ends its turn);
- merge anything into `main`;
- archive sessions unless Daniel says yes.
