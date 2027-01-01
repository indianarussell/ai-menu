# Kopi & Hearth: QR ordering and POS

A cafe app being upgraded to a full POS for restaurants in Malaysia. The screens are React; the new server is Rust.

**Current step: B4.** The menu, orders, order board, menu manager and AI Waiter run on the new server, in English, Malay and Chinese. Guests scan a table's QR code and share one basket; staff see a floor plan, take orders, and move, merge, split and close tables. Each staff device is registered, each person has a PIN and a role, managers approve voids, and an activity log records changes. Dishes have sizes, paid options, sets and translations; the kitchen has its own screen per station, portions count down, and a busy kitchen can pause orders. Printing kitchen tickets is a separate step (P1). It isn't ready for real customers yet: payments aren't recorded until B5.

| Folder | What it is |
|---|---|
| `frontend/` | The diner menu and counter screens, with baseline screenshots in `e2e/` |
| `backend/` | The new server: Rust, Axum, SeaORM. Runs on PostgreSQL, MySQL 8 or SQLite |
| `deploy/` | The whole app on one server with Docker: HTTPS, database, backups |
| `docs/` | Requirements, design, developer guide, user guide |
| `scripts/` | Database tests and the staging check |

Start with [the developer guide](docs/03-DEVELOPER-SETUP-GUIDE.md).
