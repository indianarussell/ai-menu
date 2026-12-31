# Kopi & Hearth: QR ordering and POS

A cafe app being upgraded to a full POS for restaurants in Malaysia. The screens are React; the new server is Rust.

**Current step: B1.** The menu, orders, order board, menu manager and AI Waiter run on the new server, in English, Malay and Chinese. Staff accounts come next (B2). It isn't ready for real customers yet: everyone at the counter shares one key, and payments aren't recorded.

| Folder | What it is |
|---|---|
| `frontend/` | The diner menu and counter screens, with baseline screenshots in `e2e/` |
| `backend/` | The new server: Rust, Axum, SeaORM. Runs on PostgreSQL, MySQL 8 or SQLite |
| `docs/` | Requirements, design, developer guide, user guide |
| `scripts/` | Database tests and the staging check |

Start with [the developer guide](docs/03-DEVELOPER-SETUP-GUIDE.md).
