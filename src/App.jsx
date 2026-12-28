import { Suspense, lazy } from 'react';
import { Navigate, Route, Routes } from 'react-router-dom';
import MenuPage from './pages/MenuPage.jsx';

// The counter is a staff-only surface, but diners (the overwhelming majority
// of traffic, often on café Wi-Fi via QR code) were downloading its code —
// kanban, menu manager and order override included — in the entry chunk.
// Load it on demand so the customer menu stays lean.
const CounterPage = lazy(() => import('./pages/CounterPage.jsx'));

function CounterFallback() {
  return (
    <div className="flex min-h-screen items-center justify-center bg-[#FAF7F2] text-[#6B5E54]">
      <p className="font-display text-lg">Loading counter…</p>
    </div>
  );
}

export default function App() {
  return (
    <Routes>
      <Route path="/" element={<Navigate to="/menu" replace />} />
      <Route path="/menu" element={<MenuPage />} />
      <Route
        path="/counter"
        element={
          <Suspense fallback={<CounterFallback />}>
            <CounterPage />
          </Suspense>
        }
      />
      <Route path="*" element={<Navigate to="/menu" replace />} />
    </Routes>
  );
}
