# Developer setup guide

From an empty computer to a working staging site, or a live server of your own. Updated at each build step; this version matches **B5 and P1**. Design decisions are in [02-SDD.md](02-SDD.md).

**What was tested.** Sections 2, 2.1 and 10.1 were run on Linux, with a made-up old database. For 5.9 the same programs were run without Docker, and backup and restore were tried on them; CI runs the containers. Not run yet: Windows and macOS (section 1), photo storage (5.4) and the rest of staging (section 5), which needs your own accounts. Correct this guide wherever a screen or command differs.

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
cargo run -p posctl -- setup-code
cargo run -p server
```

The first build takes several minutes. `seed-demo` adds 16 sample dishes and 12 tables. Nasi Lemak has paid extras, the Pandan Latte has sizes, the Lunch Set is a set, and the drinks belong to a Bar station. The kitchen screen is off until you switch it on in **Settings**. `setup-code` prints a code for the first staff device; it works once, for an hour. In a second terminal:

```bash
cd frontend
npm install
npm run dev
```

| Open | What it is |
|---|---|
| `http://localhost:5173/staff` | The staff screens. The first time, enter the setup code, your name and a new 6-digit PIN. That makes you the owner |
| `http://localhost:5173/admin/settings` | Outlet settings, tables, staff and devices, activity log (owner only) |

**To see the diner's menu**, open a table's own address, as a phone does after scanning: on the order board, tap **Table QRs**, choose a table, tap **Copy Link**, and paste it in a **private window**. Every private window or other browser is one more phone at that table. `/menu?table=4` no longer works, on purpose.

`curl http://localhost:3001/api/health/ready` should show `"ready":true` with `sqlite` and `memory`.

**Coming from an earlier step?** Stop the server, run `cargo run -p posctl -- migrate`, and start it again. Your dishes, orders and staff stay. `seed-demo` refuses a database that already has dishes, so to see the sample sizes and sets, delete the SQLite file and start this section again.

If the backend isn't on port 3001, copy `frontend/.env.example` to `frontend/.env`, change `BACKEND_URL`, and restart `npm run dev`.

**Another device or a second browser** needs its own code: **Settings → Staff & Devices → Add a Device**. **Lost the PIN?** `cargo run -p posctl -- reset-pin --name Aina` gives that person a new random one.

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
| `STAGING_PROBES` | `on` adds the test stream and ping. **Never in production** | `on` | – | Local, staging, until B6 |
| `SSE_MAX_SECONDS` | How long one live stream runs | `240` (default) | – | Tests only |
| `HOST`, `PORT` | Address of the local server | `127.0.0.1`, `3001` | – | Local only |
| `RUST_LOG` | Log detail | `debug` | – | Optional |
| `GEMINI_API_KEY`, `GEMINI_MODEL` | AI Waiter. Set both or neither | – | Google AI Studio, and its list of models | Optional |
| `AI_DAILY_LIMIT` | AI answers a day for the outlet, then the built-in rules take over | `500` (default) | – | Optional |
| `STORAGE_KIND` | Where dish photos go: `folder`, `s3` or `off` | `s3` | Default: `folder` locally, `off` on Vercel | Staging, production |
| `STORAGE_FOLDER` | The folder | `./photos` | – | Local only |
| `STORAGE_ENDPOINT`, `STORAGE_REGION`, `STORAGE_BUCKET`, `STORAGE_ACCESS_KEY_ID`, `STORAGE_SECRET_ACCESS_KEY` | The S3-compatible store | `https://s3.ap-southeast-1.amazonaws.com` | The storage provider | With `s3` |
| `STORAGE_PUBLIC_URL` | Where diners load photos from | `https://img.example.com` | The storage provider | With `s3` |
| `BACKEND_URL` | **Frontend only.** Where the backend runs, without `/api` at the end | `https://api.example.com` | The backend's address | Everywhere. Locally it defaults to `http://localhost:3001` |

Staging, production and each customer use separate values for all of them. Sign-in needs no variable: device keys are random and only their hashes are stored. `COUNTER_KEY` is gone; delete it wherever you set it.

On your own server, `deploy/.env` is the only file you fill in (5.9).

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
3. Add these variables: `DATABASE_URL` (direct), `DB_MAX_CONNECTIONS=3`, `EVENT_BUS=redis`, `APP_ENV=staging`, `OUTLET_CODE=kopi-hearth`, `STAGING_PROBES=on`. Photos and the AI Waiter work once their variables are added too (section 4).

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

The browser must see one address for both, because the cookies only travel there.

4. For the first staff device, run **Actions → Staging database** with `setup-code`, then open `/staff` on the frontend and enter it straight away. Everyone who can read this repository can see the code in the action's log until it is used or an hour has passed.

The menu starts empty: add dishes in the Menu Manager, or import the old ones (2.1). There are no tables either: add them under **Settings → Tables**, then print their codes from **Table QRs**.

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
- **Put HTTPS in front**, with your host's own setting, Caddy or Traefik, and set `TRUSTED_PROXY` to that program's address. Without it every visitor seems to come from one place, and they share one request limit. Outside `APP_ENV=development` the cookies are only sent over HTTPS, so on plain HTTP orders and sign-in fail.

**The backend on your own server.** Run `cargo build --release -p server` in `backend/`, then start `target/release/server` with the variables in section 4 and `APP_ENV=production`. It listens to that computer only; set `HOST=0.0.0.0` when the pages are served from another machine or a container.

**Another host**, such as Netlify, must be able to pass `/api/*` to another address, keep a stream open for 4 minutes and send it on without collecting it first. Set that up, then run `scripts/staging-check.mjs` against it before relying on it.

### 5.9 A live outlet on one server

The simplest setup for one restaurant, and the same on every host. Everything runs on one Linux server with Docker: pages, API, PostgreSQL, HTTPS and photos. No Redis and no other service is needed.

> **Before real customers:** have an accountant check your tax settings, and try a whole day with your own staff. The full list of go-live checks comes in B6.

**What you need**

| Item | What to choose |
|---|---|
| Server | A **VPS** where you are the administrator (KVM), with Ubuntu 24.04. 2 processors, 8 GB memory and 50 GB disk or more is comfortable; 4 GB is the least. In Malaysia or Singapore |
| Not suitable | Shared, web or WordPress hosting. It can't run this kind of program |
| Domain | Any registrar. You add one record, so it doesn't have to be the host |
| Storage for backups | Any private S3-style bucket at **another** company, such as Cloudflare R2 |
| Uptime check | Any free service that opens an address every few minutes and emails you |

The first build took 4½ minutes on 2 processors and used about 2 GB of memory. The API itself then needed 57 MB.

**1. Point the domain at the server.** Add an **A** record for a name such as `menu.example.com` with the server's IPv4 address. Leave out AAAA (IPv6): Docker would hide each visitor's address behind one, and they would share a request limit.

**2. Prepare the server.** Sign in with SSH as the administrator:

```bash
apt update && apt upgrade -y
curl -fsSL https://get.docker.com | sh
timedatectl set-timezone Asia/Kuala_Lumpur
ufw allow OpenSSH && ufw allow 80 && ufw allow 443 && ufw --force enable
```

Use an SSH key and switch password sign-in off. If your host has its own firewall page, open 22, 80 and 443 there too.

**3. Start the app.**

```bash
git clone YOUR-REPOSITORY /opt/kopi
cd /opt/kopi/deploy
cp .env.example .env
openssl rand -hex 24        # paste this as DB_PASSWORD
nano .env                   # and fill in the domain and the outlet
docker compose up -d --build
curl https://menu.example.com/api/health/ready
```

The last line should show `"ready":true`. The tables and the outlet are made for you. The certificate is fetched at the first visit, so the domain must already point here.

**4. Set up the first device.**

```bash
docker compose exec api posctl setup-code
```

Open `https://menu.example.com/staff` on the counter's tablet, enter the code, and choose a name and PIN. Add staff and other devices from **Settings → Staff & Devices**, and tables from **Settings → Tables**. Print the QR codes only when the domain is final: they contain it.

**5. Back up every night.** Make a private bucket at another company and a key for that bucket only (it must read and write), fill in the `BACKUP_` lines in `.env`, then run it once by hand:

```bash
./backup.sh
crontab -e      # add the next line
0 3 * * * cd /opt/kopi/deploy && ./backup.sh >> backups/log.txt 2>&1
```

It keeps 14 days on the server. In the bucket's own settings, delete files after 60 days or so. **A backup on the same server doesn't help when the server is lost**, and a host's weekly copy can lose a week of orders. Give your uptime service `https://menu.example.com/api/health/ready`.

**Everyday commands**, in `/opt/kopi/deploy`:

| To | Run |
|---|---|
| Update | `./backup.sh && git pull && docker compose up -d --build`. Screens reconnect by themselves. Do it outside opening hours |
| Go back a version | `git checkout THE-OLD-COMMIT && docker compose up -d --build` |
| Restore | `./restore.sh backups/2026-12-31-0300.dump`. The data from before stays in the database under another name |
| See the log | `docker compose logs -f api` |
| Give someone a new PIN | `docker compose exec api posctl reset-pin --name Aina` |
| Update the other programs, monthly | `apt update && apt upgrade -y && docker compose pull https db && docker compose up -d` |
| Free disk space after many updates | `docker system prune`. Never add `--volumes`: that is where the data lives |

**Move to another host.** Run `backup.sh`. On the new server do steps 2 and 3 with a copy of the same `.env`, copy the two backup files into `backups/`, and run `restore.sh`. Then change the domain's A record. Nothing in the app depends on the host, and the printed QR codes keep working as long as the domain stays the same.

**Later: more outlets.** Give each customer their own server first. When the pages, API and database must be apart, `BACKEND_URL` and `DATABASE_URL` are the only two addresses to change. A second copy of the API then needs Redis (`EVENT_BUS=redis`) and S3 storage for photos.

## 6 and 7. Later steps

| Section | Written in |
|---|---|
| 6. Adding a customer | B6 |
| 7. Moving a customer to another database | B6, with `posctl db copy` |

## 8. The print program

It runs on one computer in the restaurant, collects slips from the server and sends them to the printers. Its folder is `print-agent/`.

| Part | What it is |
|---|---|
| `backend/crates/print-protocol` | The slip's format and how it is drawn. The server and the program share it |
| `print-agent/core` | The line to the server, the journal, the printers. No window |
| `print-agent/src-tauri` | The window, the tray icon, and where the credential is kept |
| `print-agent/src` | The four screens. They reuse the main app's cards, keypad and colours |

### 8.1 Run it

Install what section 1 lists, and on Linux also:

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev
```

Windows 10 and 11 have everything else built in. Start the server and the web app as in section 2, then:

```bash
cd print-agent
npm install
npm run app
```

1. In the web app, open **Settings → Printing** and press **Connect a Computer**.
2. In the program, type `http://localhost:3001` as the address, and the code. Plain `http` is accepted only for this computer and private network addresses.
3. Add a printer with the connection **On this screen, for practice**. It needs no hardware. **Jobs → Preview** shows each slip as it would look on paper.

### 8.2 Test it

```bash
cd print-agent
cargo test          # every row of the failure table, with a simulated printer
npm run typecheck
npm test            # the four screens

cd ../backend
cargo test -p print-protocol --features draw   # pictures of slips
```

If you change how a slip looks on purpose, accept the new pictures with `ACCEPT_PICTURES=1` before that last command, and look at them in `tests/pictures/`.

**With a real printer:** give it a fixed address in the router, add it in the program, and press **Test Print**. Then accept an order with a Chinese dish name. Pull the network cable during a long slip and plug it in again: the slip comes again with "POSSIBLE DUPLICATE".

### 8.3 Build it for a customer

On Windows:

```bash
cd print-agent
npm ci
npm run installer
```

The installer appears in `target/release/bundle/nsis/`. It isn't signed yet, so Windows warns before installing: choose **More info**, then **Run anyway**. CI builds the same file for every pull request; download it from the run's page under **Artifacts**. Signing, updates and USB printers come in P2.

### 8.4 Add a way to connect a printer

1. Write a type in `core/src/drivers.rs` with the `PrinterDriver` trait. `NotStarted` means that nothing reached the printer, so trying again is safe. If in doubt, return `PartWay`.
2. Add it to `Connection` in `core/src/settings.rs` and to `driver_for`.
3. Add its fields to `PrinterDialog` in `src/PrintersScreen.tsx`.
4. Give the simulated printer in `core/tests/failures.rs` the same connection, and run the failure table over it.

### 8.5 When it doesn't print

Start it from a terminal with `RUST_LOG=debug`. The log never holds slips or the credential. Its files are in `%LOCALAPPDATA%\com.kopiandhearth.print` on Windows and `~/.local/share/com.kopiandhearth.print` on Linux: `settings.json` and `journal.jsonl`, which keeps slips for 24 hours. On Windows the credential is in the Credential Manager.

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

Contract and API tests on all three databases, because two people changing one table at once behaves differently on each. The user in each address must be allowed to create databases:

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

On your own server, see 5.9. On Vercel this is written in B6; until then, run `migrate` from **Actions → Staging database** before pushing code that needs it. To go back, promote the previous deployment in Vercel. Migrations are additive, so the older version still works.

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
| "Set Up This Device" on a tablet that worked before | The owner cancelled it, or its cookies were cleared | Make a new code under **Staff & Devices**, or with `posctl setup-code` |
| "That code is wrong, already used or too old" | Used already, or too old: 10 minutes from the screen, an hour from `posctl` | Make a new one |
| Sign-in works, but the next request asks again | The page is on plain HTTP and `APP_ENV` isn't `development` | Add HTTPS (5.9) |
| No certificate, or the browser warns | The domain doesn't point here yet, or port 80 or 443 is closed | `docker compose logs https`, then fix the A record or the firewall |
| `password authentication failed for user "kopi"` | `DB_PASSWORD` was changed after the database was made | Put the old one back |
| The menu works on this computer but a phone can't open it | Vite listens to this computer only, and the QR code holds the address in your browser's bar | `npm run dev -- --host`, open the staff screens at the address it prints, then show the code from there |
| "Please scan the QR on your table" on your own computer | This browser hasn't opened a table's address yet, or its table was closed | Section 2, "To see the diner's menu" |
| The order board has no **Tables** or shows none | The person is kitchen staff, or no tables were added | **Settings → Tables**, or `posctl seed-demo` on a test database |
| "Photo storage is not set up" | `STORAGE_KIND` is off, which is the default on Vercel | Section 5.4 |
| A photo upload fails at once with S3 | The bucket's CORS rules | Allow `PUT` and `Content-Type` from your site |
| The AI Waiter says "Simple answers for now" | No key, a wrong `GEMINI_MODEL`, a slow model, or the daily limit | The server log has the reason |
| Live stream answers 503 | Redis can't be reached | Check `REDIS_URL` and the Upstash status. Orders still save |
| `/api/staging/...` answers 404 | `STAGING_PROBES` is off | Turn it on, except in production |
| A linker error on Windows | C++ build tools missing | Install them (section 1), open a new terminal |
| Many screenshots fail by a few pixels | Different fonts | Use the container in 10.1 |
