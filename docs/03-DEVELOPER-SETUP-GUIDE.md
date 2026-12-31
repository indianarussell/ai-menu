# Developer setup guide

From an empty computer to a working staging site. Updated at each build step; this version matches **B1**. Design decisions are in [02-SDD.md](02-SDD.md).

**What was tested.** Sections 2, 2.1 and 10.1 were run on Linux, with a made-up old database. Not run yet: Windows and macOS (section 1), photo storage (5.4) and the rest of staging (section 5), which needs your own accounts. Correct this guide wherever a screen or command differs.

## 1. Install

| Tool | Version | Windows | macOS | Linux (Debian, Ubuntu) |
|---|---|---|---|---|
| Git | any | `winget install Git.Git` | `xcode-select --install` | `sudo apt install git` |
| Rust | set by `backend/rust-toolchain.toml` | `winget install Rustlang.Rustup` | [rustup.rs](https://rustup.rs) | [rustup.rs](https://rustup.rs) |
| C compiler, for the built-in SQLite | any | Visual Studio Build Tools, "Desktop development with C++" | included above | `sudo apt install build-essential` |
| Node.js | 22 or later | `winget install OpenJS.NodeJS.LTS` | [nodejs.org](https://nodejs.org) | [nodejs.org](https://nodejs.org) |

Commands below are for macOS, Linux, or Git Bash on Windows.

## 2. Run it locally with SQLite

No database server and no Redis.

```bash
cd backend
cp .env.example .env
cargo run -p posctl -- migrate
cargo run -p posctl -- outlet-init --name "Kopi & Hearth"
cargo run -p posctl -- seed-demo
cargo run -p server
```

The first build takes several minutes. `seed-demo` adds the 15 sample dishes. In a second terminal:

```bash
cd frontend
npm install
npm run dev
```

| Open | What it is |
|---|---|
| `http://localhost:5173/menu?table=4` | The diner's menu |
| `http://localhost:5173/counter` | The order board. The key is `COUNTER_KEY` in `backend/.env` |
| `http://localhost:5173/admin/settings` | Outlet settings |

`curl http://localhost:3001/api/health/ready` should show `"ready":true` with `sqlite` and `memory`.

If the backend isn't on port 3001, copy `frontend/.env.example` to `frontend/.env`, change `BACKEND_URL`, and restart `npm run dev`.

SST is off until you enter an SST number in the settings. The AI Waiter uses its built-in rules until you set `GEMINI_API_KEY`.

### 2.1 Bring the old menu and orders over

Use an empty database: run `migrate` and `outlet-init`, but not `seed-demo`. Work from a **copy** of the old database.

```bash
cargo run -p posctl -- import-legacy --from "sqlite:///full/path/dev.sqlite3" --dry-run
cargo run -p posctl -- import-legacy --from "sqlite:///full/path/dev.sqlite3"
```

The first line checks everything and saves nothing. Compare its dish count, order count and total with the old system before running the second. An outlet that already has dishes is refused.

- Old orders keep their totals. Their payment method is recorded as *unknown*, and sales reports will leave them out.
- Halal status and allergens become *not recorded*. **Someone must fill them in before opening.** The old system guessed them.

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
| `COUNTER_KEY` | The shared key staff type. Without it nobody can open the staff screens. Goes away in B2 | 20 or more random characters | `openssl rand -hex 16` | All, until B2 |
| `GEMINI_API_KEY`, `GEMINI_MODEL` | AI Waiter. Set both or neither | – | Google AI Studio, and its list of models | Optional |
| `AI_DAILY_LIMIT` | AI answers a day for the outlet, then the built-in rules take over | `500` (default) | – | Optional |
| `STORAGE_KIND` | Where dish photos go: `folder`, `s3` or `off` | `s3` | Default: `folder` locally, `off` on Vercel | Staging, production |
| `STORAGE_FOLDER` | The folder | `./photos` | – | Local only |
| `STORAGE_ENDPOINT`, `STORAGE_REGION`, `STORAGE_BUCKET`, `STORAGE_ACCESS_KEY_ID`, `STORAGE_SECRET_ACCESS_KEY` | The S3-compatible store | `https://s3.ap-southeast-1.amazonaws.com` | The storage provider | With `s3` |
| `STORAGE_PUBLIC_URL` | Where diners load photos from | `https://img.example.com` | The storage provider | With `s3` |
| `COOKIE_SECRET`, `APP_ORIGIN` | Sign-in cookies | – | 32 random bytes; the site's address | From B2 |
| `BACKEND_URL` | **Frontend only.** Where the backend runs, without `/api` at the end | `https://api.example.com` | The backend's address | Everywhere. Locally it defaults to `http://localhost:3001` |

Staging, production and each customer use separate values for all of them.

## 5. Staging

> **Keep this away from a live site.** `backend/` is now the Rust server, and the old one is gone. If a Vercel project already deploys `backend/` from `main`, don't merge this into `main` until staging has passed and the old data has been imported. Work on the `staging` branch.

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
3. Add these variables: `DATABASE_URL` (direct), `DB_MAX_CONNECTIONS=3`, `EVENT_BUS=redis`, `APP_ENV=staging`, `OUTLET_CODE=kopi-hearth`, `STAGING_PROBES=on`, `COUNTER_KEY`. Photos and the AI Waiter work once their variables are added too (section 4).

### 5.3 Redis

1. In the backend project, open **Storage → Create Database → Upstash for Redis**.
2. If asked, let Vercel manage the Upstash account. **Don't add a payment card**; that ends the free plan.
3. Name it `kopi-staging-redis`, choose **Singapore** and the **Free** plan, and connect it to the backend project only.
4. Under **Settings → Environment Variables**, check that `REDIS_URL` exists and starts with `rediss://`. The `KV_REST_API_*` values are not used.
5. **Redeploy.** New variables reach only new deployments.

### 5.4 Photos and the frontend project

**Photos**, optional. Create a bucket in any S3-compatible store and a key that may only write to that bucket. The browser uploads straight to it, so the bucket's CORS rules must allow `PUT` from your site's address with the header `Content-Type`. Diners need to be able to read the files at `STORAGE_PUBLIC_URL`. Without this, staff can still paste a photo's address.

**Frontend.**

1. Add a second Vercel project with **Root Directory** `frontend` and **Production Branch** `staging`.
2. Add the variable `BACKEND_URL` with the backend's address, such as `https://kopi-api-staging.vercel.app`. Tick **Preview** too if you use preview deployments.
3. Deploy. `frontend/vercel.ts` reads the variable during the build, and the build stops with a clear message if it is missing or wrong. After changing it, **redeploy**.

The browser must see one address for both, because the cookies only travel there. The menu starts empty: add dishes in the Menu Manager, or import the old ones (2.1).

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

### 5.8 Other hosts and servers

`BACKEND_URL` works the same way everywhere. The browser sees one address, and whatever serves the pages passes `/api` on. The backend can run anywhere, and **no CORS settings are needed**.

| The pages are on | What reads `BACKEND_URL` | A change needs |
|---|---|---|
| Your computer | `vite.config.ts`, from `frontend/.env` | Restart `npm run dev` |
| Vercel | `vercel.ts` | Redeploy |
| Any server with Docker | `nginx/default.conf.template` | Restart the container |

**Docker with nginx.** The image doesn't contain the address, so one image works for every customer.

```bash
cd frontend
docker build -t kopi-web .
docker run -d --name kopi-web -p 8080:80 -e BACKEND_URL=https://api.example.com kopi-web
curl http://localhost:8080/api/health/ready
```

- Use a domain name or an IP address. Inside the container, `localhost` means the container itself.
- Set `PORT` if your host tells the container which port to use.
- **Put HTTPS in front**, with your host's own setting, Caddy or Traefik. Outside `APP_ENV=development` the cookies are only sent over HTTPS, so on plain HTTP orders and sign-in fail.

**The backend on your own server.** Run `cargo build --release -p server` in `backend/`, then start `target/release/server` with the variables in section 4 and `APP_ENV=production`. It listens to that computer only; set `HOST=0.0.0.0` when the pages are served from another machine or a container.

**Another host**, such as Netlify, must be able to pass `/api/*` to another address, keep a stream open for 4 minutes and send it on without collecting it first. Set that up, then run `scripts/staging-check.mjs` against it before relying on it.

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
npm test
npm run build && npm run budget
npx playwright install chromium
npm run test:e2e
npm run test:live
```

`test:e2e` compares pictures and checks behaviour with a pretend server. `test:live` builds the real server, gives it a new SQLite file, and drives a counter and several phones against it. CI runs it twice, the second time through the Docker image.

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
| The browser shows a CORS error | The page is calling the backend directly, usually an older build that used `VITE_API_URL` | Set `BACKEND_URL` on the frontend and rebuild. Remove `VITE_API_URL`. The backend needs no CORS setting |
| `BACKEND_URL is not set` during a build or start | The variable is missing on the frontend | Section 5.4 or 5.8 |
| `/api` answers 502 or 508 | The backend is down, or `BACKEND_URL` is the frontend's own address | It must be the **backend's** address |
| Orders or sign-in fail only on your own server | The site is on plain HTTP | Add HTTPS (5.8) |
| Staff can't sign in with the right key | `COUNTER_KEY` is not set on the server, or ten tries in five minutes | Set it and restart, or wait five minutes |
| The menu works on this computer but a phone can't open it | Vite listens to this computer only | `npm run dev -- --host`, then open the address it prints |
| "Photo storage is not set up" | `STORAGE_KIND` is off, which is the default on Vercel | Section 5.4 |
| A photo upload fails at once with S3 | The bucket's CORS rules | Allow `PUT` and `Content-Type` from your site |
| The AI Waiter says "Simple answers for now" | No key, a wrong `GEMINI_MODEL`, a slow model, or the daily limit | The server log has the reason |
| Live stream answers 503 | Redis can't be reached | Check `REDIS_URL` and the Upstash status. Orders still save |
| `/api/staging/...` answers 404 | `STAGING_PROBES` is off | Turn it on, except in production |
| A linker error on Windows | C++ build tools missing | Install them (section 1), open a new terminal |
| Many screenshots fail by a few pixels | Different fonts | Use the container in 10.1 |
