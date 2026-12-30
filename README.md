# Kopi & Hearth: QR ordering and POS

A cafe app being upgraded to a full POS for restaurants in Malaysia. The screens are React; the new server is Rust.

**Current step: B0.** The new server has its foundation only. The menu and orders still run on the old one.

| Folder | What it is |
|---|---|
| `frontend/` | The diner menu and counter screens, with baseline screenshots in `e2e/` |
| `backend/` | The new server: Rust, Axum, SeaORM. Runs on PostgreSQL, MySQL 8 or SQLite |
| `legacy-backend/` | The old Hono server, used until B1 replaces it |
| `docs/` | Requirements, design, developer guide, user guide |
| `scripts/` | Database tests and the staging check |

Start with [the developer guide](docs/03-DEVELOPER-SETUP-GUIDE.md).
