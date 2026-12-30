# Developer setup guide

From an empty computer to a working staging site. Updated at each build step; this version matches **B0**. Design decisions are in [02-SDD.md](02-SDD.md).

**What was tested.** Sections 2, 3 and 10.1 were run on Linux from a fresh copy. Installing on Windows and macOS (section 1), and staging (section 5), have not been run yet; staging needs your own accounts. Correct this guide wherever a screen or command differs.

## 1. Install

| Tool | Version | Windows | macOS | Linux (Debian, Ubuntu) |
|---|---|---|---|---|
| Git | any | `winget install Git.Git` | `xcode-select --install` | `sudo apt install git` |
| Rust | set by `backend/rust-toolchain.toml` | `winget install Rustlang.Rustup` | [rustup.rs](https://rustup.rs) | [rustup.rs](https://rustup.rs) |
| C compiler, for the built-in SQLite | any | Visual Studio Build Tools, "Desktop development with C++" | included above | `sudo apt install build-essential` |
| Node.js | 22 or later | `winget install OpenJS.NodeJS.LTS` | [nodejs.org](https://nodejs.org) | [nodejs.org](https://nodejs.org) |
| Bun, only for the old backend, until B1 | any | [bun.sh](https://bun.sh) | [bun.sh](https://bun.sh) | [bun.sh](https://bun.sh) |

Commands below are for macOS, Linux, or Git Bash on Windows.

## 2. Run it locally with SQLite

No database server and no Redis.

```bash
cd backend
cp .env.example .env
cargo run -p posctl -- migrate
cargo run -p posctl -- outlet-init --name "Kopi & Hearth"
cargo run -p server
```

The first build takes several minutes. In a second terminal:

```bash
curl http://localhost:3001/api/health/ready
```

You should see `"ready":true` with `sqlite` and `memory`.

**During B0 there are two backends.** The screens still use the old one. To see the app itself:

```bash
cd legacy-backend && npm install && cp .env.example .env && npm run db:setup && npm run api
```

```bash
cd frontend && npm install && npm run dev
```

Open `http://localhost:5173/menu?table=4` and `http://localhost:5173/counter`. The counter key is in `legacy-backend/.env`. From B1, start the frontend with `API_TARGET=http://localhost:3001 npm run dev` instead.

## 3. Switch local work to MySQL 8

```bash
docker run -d --name kopi-mysql -e MYSQL_ROOT_PASSWORD=root -e MYSQL_DATABASE=kopi -p 3306:3306 mysql:8.0
```

In `backend/.env` change one line:

```bash
DATABASE_URL=mysql://root:root@127.0.0.1:3306/kopi
```

Then repeat `migrate` and `outlet-init` from section 2. The new database starts empty.

## 4. Environment variables

| Name | What it does | Example | Where to get it | Needed in |
|---|---|---|---|---|
| `DATABASE_URL` | Chooses and connects the database | `sqlite://dev.db?mode=rwc` | Prisma: the **direct** address, `db.prisma.io` | All |
| `DB_MAX_CONNECTIONS` | Connections per server instance | `3` (default) | – | All |
| `DB_POOLED` | `on` when the address goes through a transaction-mode pooler | `off` (default) | – | Only with a pooler |
| `EVENT_BUS` | `memory` or `redis` | `redis` | – | All. Vercel accepts only `redis` |
| `REDIS_URL` | Redis connection, starting with `rediss://` | – | Added by Upstash | Staging, production |
| `APP_ENV` | Names the environment in Redis keys. `production` hides debug headers | `staging` | – | Staging, production |
| `OUTLET_CODE` | Short outlet name: small letters, digits, hyphens | `kopi-hearth` | You choose, and never change it | All |
| `OUTLET_TIMEZONE` | Used by `outlet-init` | `Asia/Kuala_Lumpur` (default) | – | Other timezones only |
| `STAGING_PROBES` | `on` adds the test stream and ping. **Never in production** | `on` | – | Local, staging, until B3 |
| `SSE_MAX_SECONDS` | How long one live stream runs | `240` (default) | – | Tests only |
| `HOST`, `PORT` | Address of the local server | `127.0.0.1`, `3001` | – | Local only |
| `RUST_LOG` | Log detail | `debug` | – | Optional |
| `GEMINI_API_KEY`, `GEMINI_MODEL` | AI Waiter | – | Google AI Studio | From B1 |
| `STORAGE_*` | Dish photos | – | The storage provider | From B1 |
| `COOKIE_SECRET`, `APP_ORIGIN` | Sign-in cookies | – | 32 random bytes; the site's address | From B2 |
| `API_TARGET` | Where the frontend's dev server sends `/api` | `http://localhost:3001` | – | Local frontend |

Staging, production and each customer use separate values for all of them.

## 5. Staging

> **Keep this away from a live site.** The old backend has moved to `legacy-backend/`, and `backend/` is now the new one, which has no menu or orders until B1. If a Vercel project already deploys `backend/` from `main`, don't merge this into `main` yet. Work on the `staging` branch.

### 5.1 Database: Prisma Postgres

1. In the Prisma Console, create a project with **Prisma Postgres** in **Singapore (`ap-southeast-1`)**. The region can't be changed later.
2. Copy the **direct** connection string, on `db.prisma.io`. Copy the pooled one, on `pooled.db.prisma.io`, as well.
3. In GitHub, open **Settings → Environments**, create `staging`, and add two secrets: `DATABASE_URL` (direct) and `DATABASE_URL_POOLED`.
4. Open **Actions → Staging database** and run it three times: `migrate`, `outlet-init`, then `check-db`. The last should say `0 of 40 transactions failed`. GitHub shows this action only once the file is on your default branch, so copy `.github/workflows/staging-database.yml` there by itself first. It changes nothing in the live app.
5. Run `check-db` again with **Use the pooled address** ticked, and write the result in 5.6. Keep using the direct address even if this passes, unless connections run short.

`check-db` adds test rows and removes them. Don't run it on a live restaurant's database during opening hours.

### 5.2 Backend project

1. In Vercel, add a project from this repository. Set **Root Directory** to `backend` and name it `kopi-api-staging`.
2. Under its Git settings, set the **Production Branch** to `staging`. Preview deployments sit behind Vercel's login, which would block the frontend.
3. Add these variables: `DATABASE_URL` (direct), `DB_MAX_CONNECTIONS=3`, `EVENT_BUS=redis`, `APP_ENV=staging`, `OUTLET_CODE=kopi-hearth`, `STAGING_PROBES=on`.

### 5.3 Redis

1. In the backend project, open **Storage → Create Database → Upstash for Redis**.
2. If asked, let Vercel manage the Upstash account. **Don't add a payment card**; that ends the free plan.
3. Name it `kopi-staging-redis`, choose **Singapore** and the **Free** plan, and connect it to the backend project only.
4. Under **Settings → Environment Variables**, check that `REDIS_URL` exists and starts with `rediss://`. The `KV_REST_API_*` values are not used.
5. **Redeploy.** New variables reach only new deployments.

### 5.4 Frontend project

1. Edit `frontend/vercel.json` on the `staging` branch: replace `YOUR-BACKEND.vercel.app` with the backend's address. Commit and push.
2. Add a second Vercel project with **Root Directory** `frontend` and **Production Branch** `staging`. Leave `VITE_API_URL` unset, so the browser sees one address.

The menu will be empty until B1. That is expected.

### 5.5 Check it

```bash
curl https://YOUR-FRONTEND.vercel.app/api/health/ready
node scripts/staging-check.mjs https://YOUR-FRONTEND.vercel.app
```

The second command takes 5½ minutes and must end with four `PASS` lines. It uses the frontend's address on purpose, to test the rewrite too.

If only the last line fails, Vercel served everything from one instance. Make a second deployment that shares the same variables, then run:

```bash
node scripts/staging-check.mjs https://YOUR-FRONTEND.vercel.app --ping-url https://THE-OTHER-DEPLOYMENT.vercel.app
```

### 5.6 Record the results

B0 is finished when this table is filled in.

| Measure | How | Result |
|---|---|---|
| Direct connection, 40 parallel | 5.1 step 4 | |
| Pooled connection, 40 parallel | 5.1 step 5 | |
| Four staging checks | 5.5 | |
| 95% delivery time | 5.5 | |
| Server time for `/api/health/ready`, warm and cold | Vercel logs, `ms=` | |
| Redis commands for 100 pings with two instances | Upstash counter before and after `staging-check.mjs --ping-every 1 --seconds 110` | |
| Vercel memory-hours for one stream open for 1 hour | Vercel **Usage**, before and after | |
| SQL statements for 100 pings | Prisma usage page. Expect about 500 | |

**Afterwards, close every staging tab.** One open screen keeps an instance, and its bill, running.

### 5.7 Free limits

| Service | Free each month | Runs out after |
|---|---|---|
| Vercel Hobby | 360 GB-hours of memory; personal use only | About 180 hours with one stream open |
| Prisma Postgres | 200,000 statements | About 40,000 of the smallest writes |
| Upstash | 500,000 commands | Measure in 5.6 |

A live restaurant needs Vercel Pro and its own paid Redis.

## 6 to 8. Later steps

| Section | Written in |
|---|---|
| 6. Adding a customer | B6 |
| 7. Moving a customer to another database | B6, with `posctl db copy` |
| 8. Building, signing and testing the print agent | P1 and P2 |

## 9. Adding a feature

Follow one that exists: the staging ping. A real feature has the same parts, in this order.

| Part | File |
|---|---|
| 1. Requirement and its checks | `docs/01-FRS.md` |
| 2. Rule and event, with tests | `backend/crates/domain/src/event.rs` |
| 3. Table, if needed | A **new** file in `backend/crates/migration/src/`, listed in `lib.rs` |
| 4. Entity and repository | `backend/crates/infra/src/entities/outbox.rs`, `repositories.rs` |
| 5. Contract test | `backend/crates/infra/tests/contract.rs` |
| 6. Command | `backend/crates/application/src/probe.rs` |
| 7. Route and its types | `backend/crates/api/src/staging.rs`, then add it to `openapi.rs` |
| 8. HTTP test | `backend/crates/api/tests/http.rs` |
| 9. TypeScript types | `npm run api:generate` |
| 10. Screen and Playwright test | `frontend/` |

Three habits that keep it portable: no SQL text, no check for which database is running outside `infra/src/dialect/`, and every length limit enforced in the domain, because SQLite ignores them.

## 10. Tests and releases

### 10.1 Tests

```bash
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Contract tests on all three databases. The user in each address must be allowed to create databases:

```bash
TEST_POSTGRES_URL=postgres://postgres:postgres@localhost:5432/postgres \
TEST_MYSQL_URL=mysql://root:root@127.0.0.1:3306/mysql \
./scripts/test-databases.sh
```

The Redis test is skipped unless `TEST_REDIS_URL` is set. It disconnects every subscriber on that server, so use a local Redis only.

```bash
cd frontend
npm run typecheck
npm run build && npm run budget
npx playwright install chromium
npm run test:e2e
```

**Screenshots** must be compared on the system that made them, or text differs slightly. If they fail on your computer, use the same container as CI:

```bash
docker run --rm -v "$PWD":/app -w /app mcr.microsoft.com/playwright:v1.63.0-noble sh -c "npm ci && npm run test:e2e"
```

That replaces `node_modules` with Linux files, so run `npm install` again afterwards. Update a baseline only for a change listed in the build step's summary: `npm run test:e2e:update`.

After changing a Rust route or type, run `npm run api:generate` in `frontend/` and commit the result. CI fails if you forget.

### 10.2 Release, rollback, backup

Written in B6. Until then: run `migrate` from **Actions → Staging database** before pushing code that needs it. To go back, promote the previous deployment in Vercel. Migrations are additive, so the older version still works.

## 11. Troubleshooting

| You see | Likely cause | Do this |
|---|---|---|
| `DATABASE_URL is not set` | No `.env`, or you started from another folder | Run from `backend/`, after `cp .env.example .env` |
| `ready: false`, `database.connected: false` | Tables missing, or a wrong address | `posctl migrate`; the log has the reason |
| `outletConfigured: false` | `outlet-init` not run, or another `OUTLET_CODE` | Run `outlet-init` with the same `OUTLET_CODE` |
| `SQLite can't be used on Vercel` | Local address copied to Vercel | Use the PostgreSQL address, redeploy |
| `EVENT_BUS=memory can't be used on Vercel` | `EVENT_BUS` missing | Add `EVENT_BUS=redis`, redeploy |
| `prepared statement ... already exists` | A pooled address in normal mode | Use the direct address, or `DB_POOLED=on` |
| `unsupported startup parameter: extra_float_digits` | Your own PgBouncer refuses a setting the driver sends | Add `ignore_startup_parameters = extra_float_digits` to PgBouncer |
| Live stream answers 503 | Redis can't be reached | Check `REDIS_URL` and the Upstash status. Orders still save |
| `/api/staging/...` answers 404 | `STAGING_PROBES` is off | Turn it on, except in production |
| A linker error on Windows | C++ build tools missing | Install them (section 1), open a new terminal |
| Many screenshots fail by a few pixels | Different fonts | Use the container in 10.1 |
