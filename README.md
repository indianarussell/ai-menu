# Kopi & Hearth — QR Restaurant Menu, AI Waiter & Counter Dashboard

A mobile-first QR dining web app built with **React (Vite)**, **Tailwind CSS v4**, and **Lucide icons**.

## Quick Start

1. **Install dependencies**
   ```bash
   npm install
   ```
2. **Optional: Enable live Gemini AI Waiter**
   Copy `.env.example` to `.env` and set your Gemini API key:
   ```env
   VITE_GEMINI_API_KEY=your_key_here
   ```
   > Without an API key, the AI Waiter runs in **Smart Local Mode** (rule-based natural language fallback supporting weather recommendations, specials, best sellers, and direct add-to-basket actions).
3. **Start the dev server**
   ```bash
   npm run dev
   ```
4. **Open side by side to test real-time sync**
   - Customer QR Menu (Table 4): `http://localhost:5173/menu?table=4`
   - Live Counter Order Dashboard: `http://localhost:5173/counter`

## Development

- `npm test` — Vitest unit tests for the service layer (`src/services/*.test.js`: order totals/lifecycle, menu CRUD, local AI waiter parsing, weather fallback). Runs in Node against an in-memory `localStorage` shim (`src/test/setup.js`), no browser needed.
- `npm run build` — production build. The staff counter (`/counter`) is code-split via `React.lazy`, so diners only download the customer menu bundle.
- CI (`.github/workflows/ci.yml`) runs tests + build on every push and pull request.

## Key Features

- **Real-time multi-tab order sync** via `localStorage` + `BroadcastChannel` isolated cleanly in [`src/services/orderService.js`](src/services/orderService.js).
- **POS-ready order schema** (`orderId`, `orderNumber`, `tableNumber`, `items[]`, `subtotal`, `tax`, `serviceCharge`, `total`, `currency`, `status`, `source`, `createdAt`, `updatedAt`, `posSynced`) with a `syncOrderToPOS()` hook ready for future StoreHub/Loyverse/webhook integration.
- **Context-aware Floating AI Waiter** using live Open-Meteo weather (with Kota Samarahan / Kuching fallback and manual header overrides) + structured `add_to_basket` function calling.
- **Table QR Code Generator** modal for testing Tables 1–8 instantly.
- **Counter Kanban Board** (`New Orders` → `Preparing` → `Ready / Completed`) with live elapsed timers, audio chime alert toggle, status/table filters, and daily RM sales summary.

## Swapping to Supabase / Firebase Later

All persistence and realtime subscriptions live inside `src/services/orderService.js`. Replace:
- `readOrders` / `writeOrders` / `createOrder` / `updateOrderStatus` with your Supabase or Firestore calls.
- `subscribeOrders` with Supabase Realtime or Firestore `onSnapshot`.
- `syncOrderToPOS` with your POS webhook or kitchen printer API call.
