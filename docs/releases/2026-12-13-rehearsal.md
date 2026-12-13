# Release rehearsal, 2026-12-13

On the night before the release of `dev` into `main` (ADR 0010), every step that CI and the deploy
run was done once on this machine, on the tip of `origin/dev`. The point is that the release PR
passes and deploys the first time. Nobody opened the release PR, pushed to `main` or touched the
live server.

Rehearsed on `dev` at `a94e6c25`. `main` is at `f3789c5a` (2026-11-20, world format 123). `dev` is
1,319 commits ahead, at world format 158. `main` is an ancestor of `dev`, so the release PR has no
conflicts.

## Result

Every CI step passed locally. Nothing is red.

| CI job and step                                                 | Result                                                                             |
| :-------------------------------------------------------------- | :--------------------------------------------------------------------------------- |
| `check`: `pnpm install --frozen-lockfile`                       | passed                                                                             |
| `check`: `pnpm audit --prod --audit-level=moderate`             | passed                                                                             |
| `check`: `node scripts/check-file-size.mjs`                     | passed                                                                             |
| `check`: `pnpm lint`                                            | passed                                                                             |
| `check`: `pnpm knip`                                            | passed                                                                             |
| `check`: `pnpm typecheck`                                       | passed                                                                             |
| `check`: `pnpm test` (the full suite)                           | passed, 1,891 tests                                                                |
| `rust`: `cargo fmt --all --check`                               | passed                                                                             |
| `rust`: `cargo clippy --workspace --all-targets -- -D warnings` | passed                                                                             |
| `rust`: `cargo nextest run --workspace`                         | passed, 3,767 tests                                                                |
| `browser`: `pnpm test:browser`                                  | passed, all 26 flows                                                               |
| `image`: the `Dockerfile`                                       | **not built here** (see below); its release binaries and client were built and run |

The `check` and `rust` jobs have also passed on Linux in CI all day on the `dev` PRs; the last one
(#1909) holds the same code as this `dev` tip.

### What was fixed

- **#1911: the slowest Rust tests took up to 36 s on CI**, more than half of nextest's 60 s limit
  (`.config/nextest.toml`). They took about 3 s before Epic 134. A debug check in
  `crates/csp-sim/src/awake.rs` rebuilt every resting city's lists on every one of the dozens of
  readings in a tick. It now runs once a tick. Only tests ran it; the live server never did. The
  check is a little weaker for it, and the PR says how.

### What could not be checked here

- **The Docker image was not built.** Docker Desktop on this machine stops at start (it can't
  remove a stale socket file under `AppData\Local\Docker\run`). Instead, the release binaries were
  built with the Dockerfile's own command and the client with `pnpm build`, and both were run (see
  "The new server on a fresh world").
- **The Dockerfile's binaryen step has never been built anywhere.** #1651 added it on 2026-11-26.
  It downloads binaryen 132 and runs `wasm-opt` on the rules module. That PR expected the `dev` PR
  to build the image, but PRs into `dev` skip the `image` job. Its download URL and checksum match
  binaryen's published release. If the step fails, the release PR's `image` job goes red, before
  anything reaches `main`.

## What CI and the deploy run

All of it is in `.github/workflows/ci.yml`. A change to docs only (`docs/**`, `*.md`) runs nothing.

**On the release PR `dev` → `main`**, four jobs on `ubuntu-24.04`:

1. `check`: install, audit, file size, lint, knip, typecheck, tests (the table above).
2. `rust`: fmt, clippy, nextest.
3. `browser`: `pnpm test:browser`, which builds the server and the client, makes a small creative
   world and plays 26 flows in Chrome. If a flow fails, its screenshots and the server log are
   uploaded as the `browser-test` artifact. **This job has never run in CI yet:** it came with Epic
   126 (2026-12-05), after the last release.
4. `image`, after `check` and `rust`: builds the `Dockerfile` without pushing it.

**On the merge (the push to `main`):** `check` and `rust` run again. Then `image` builds and pushes
`ghcr.io/dasanten/strategy-code-poc:<first 12 characters of the merge commit>` and `:latest`. Then
`deploy` runs, but only while the repository variable `DEPLOY_ENABLED` is `true`. It copies
`deploy/compose.yml` and `deploy/Caddyfile` to the server and runs `docker compose pull` and
`docker compose up -d` there. `browser` does not run on the push.

**The `deploy` job goes green even if the server will not start**, because `docker compose up -d`
returns as soon as the container is started. After this release that is exactly what happens, until
the world is reset (next section).

## What the deploy does to the live world

The live world is format 123. This release has no migration from before format 158 (ADR 0035),
because the world is generated again.

When the new server starts on the old world, it:

1. writes a backup, `/backups/world-<time>-start.db`;
2. brings the tables up to date (no table changed since `main`);
3. reads the latest world save, sees format 123, and **refuses it**: "the saved world is format
   123, from before the new world (format 158); stop the server and run `csp-admin reset-world`
   (ADR 0035)". It exits with code 1 and never touches the world.

This was tested here with the release binaries on a database whose save was set to format 123: the
backup was written, the message came, and the server exited with 1.

**If you do nothing**, compose restarts the server (`restart: unless-stopped`), Docker waiting a
little longer each time, up to a minute. The game stays down, and **every restart writes another
full copy of the database into `/backups`**, kept for 14 days. That can be up to 60 copies an hour,
so a large database can fill the disk overnight. Do the reset as soon as the deploy job is done.

## How to release, step by step

1. **Before you start:** decide on #1911 (merge it into `dev` first or not; it only changes a
   test's speed). Tell your Players that the world starts again: their accounts, passwords,
   invite codes and scripts stay, but every city, resident and good goes.
2. **Open the PR `dev` → `main`** on GitHub. Its body lists the epics and bugs (see "New for
   Players" below).
3. **Wait for CI.** Four jobs: `check`, `rust`, `browser`, `image`. Here `check` took a few minutes,
   `rust` about 5 minutes of tests, `browser` about 7 minutes. If `image` fails at the binaryen
   step, see "What could not be checked here".
4. **Merge it.** CI runs again on `main`, builds and pushes the image and deploys it. When the
   `deploy` job is done, the server is stuck restarting, as described above.
5. **Reset the world on the server**, in the deploy directory (`~/strategy-code-poc` by default).
   These are the README's steps (Deploy, The reset). With `IMAGE_TAG` unset, compose uses
   `:latest`, which is the new image.

   ```bash
   docker compose stop server
   docker compose run --rm --no-deps server csp-admin reset-world
   ```

   That second command changes nothing. It lists what goes and what stays, then ends with "Add
   --yes to reset" and code 1. Then reset:

   ```bash
   docker compose run --rm --no-deps server csp-admin reset-world --yes
   docker compose up -d server
   ```

   The reset first backs the database up into `/backups` (`world-<time>-reset.db`, never deleted),
   then picks a new seed and stores the new land. Tested here, it took 7 s. On start the server
   generates the new world, which took 3 s here (not the 30 minutes of older notes), and saves
   every 30 ticks.

6. **Clear the extra backups** that the restarts wrote, if there are many:
   `docker compose exec server sh -c 'ls -lt /backups | head -40'`. Keep the newest `-start` file
   from before the reset and the `-reset` file. The rest are copies of the same old world.

## How to check the live game afterwards

- `docker compose ps`: `server` is `Up`, not `Restarting`.
- `docker compose logs --tail 20 server`: a `backup written` line, then "world at tick 0, ticking
  every 1000 ms", and no `ERROR`.
- `https://<your domain>/api/health` answers `{"ok":true,"tick":…}`, and the tick goes up.
- Open the game and log in with your account. You should see **Found your realm**. Found one, and
  the city view should show the Horse offer and the First day card. That is what happened here
  after the reset, with an account kept from before it.

## How to roll back

Follow the README (Deploy, Rolling back). The previous image is `f3789c5a65ee`, the merge of #1493
on `main`. In short:

```bash
export IMAGE_TAG=f3789c5a65ee
docker compose stop server
docker compose run --rm --no-deps -T --entrypoint sh server -c 'cp /backups/<the -reset file> /data/world.db && rm -f /data/world.db-wal /data/world.db-shm'
docker compose up -d server
```

Restore the `-reset` file (the old world as it was just before the reset), never a backup from
after it: the old server refuses a world of format 158. Everything played on the new world is lost.
Afterwards, revert the release on `main` with a PR too, or the next push to `main` deploys the new
image again.

## New for Players since the last release

What `main` gets from `dev`, from the merged epic PRs, newest last:

- **A new world** (Epics 100–102). One big mainland with islands that only boats reach. Players
  start together in heartlands, with poor but safe land. Richer land lies in the frontier, and the
  richest on the islands. Nodes are poor, normal or rich. Coal and Gold ore are new and found only
  outside the heartlands. A smelter makes Steel for better swords, shields and armour. Rich mines
  run dry, and a new vein turns up somewhere else, unseen.
- **Goods get used** (Epic 97). Buildings wear and decay, tools wear out, and buildings need
  repairing.
- **NPC cities with intent** (Epic 98). NPC cities have a temperament, remember who hurt them,
  pick a stance and act on it.
- **An heir** (Epic 103). Name an heir, and at your Leader's death the realm carries on with the
  heir's city.
- **Safe start** (Epic 104). Your first residents start with spears, and a stable hand keeps the
  horses fed while you are away.
- **Walls and sieges** (Epics 105–110). Walls give the high ground. There are stone walls and
  towers that see further, and you can equip a weapon, a shield and armour, which others see. Bows
  and crossbows need Arrows. Rams and catapults break walls.
- **Realm control mode** (Epic 112). Say what to build and where, then pick who does it.
- **A quicker start** (Epics 113–116). The first building can go up in the first minute. Wood is
  close by. Residents can gather Wood, Food and Stone by hand. Drifters join small realms. Zeal lets
  your Leader rally a crew to work three times as fast while you are online.
- **Pixel art** (Epics 118–119). The map can be drawn in pixel art, and the whole interface has a
  new pixel look: a command bar along the bottom, a sidebar of lists, and cards as bottom sheets on
  phones.
- **A faster clock** (Epic 132). A game day takes about 6 real minutes instead of 24, and
  residents walk a tile in about 2 s.
- **Overview and city view** (Epic 133). The map shows every city as its emblem and name. Enter a
  city to see its buildings, residents and piles up close.
- **Resting cities** (Epic 134). A city nobody touches is worked out once and then simply grows by
  its days, so the land can hold many more cities. There are 63 on the new land.
- **First-hour play tests** (2026-12-12). Clearer first-hour guidance (Work here, a first-hour
  card, Pairing and Food prompts, a Food outlook), better cards, and many bug fixes from play tests
  and game-year runs.
