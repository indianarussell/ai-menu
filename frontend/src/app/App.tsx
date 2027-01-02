import { lazy, Suspense } from 'react';
import { MutationCache, QueryCache, QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { Navigate, Route, Routes } from 'react-router-dom';
import { ApiProblem } from '../api/client';

// One download per kind of visitor. A diner never loads the staff screens.
const MenuPage = lazy(() => import('../features/guest-menu/MenuPage'));
const ScanPage = lazy(() => import('../features/guest-menu/ScanPage'));
const CounterPage = lazy(() => import('../features/order-board/CounterPage'));
const KitchenPage = lazy(() => import('../features/kitchen/KitchenPage'));
const SettingsPage = lazy(() => import('../features/admin/SettingsPage'));
const TablesPage = lazy(() => import('../features/admin/TablesPage'));
const QrCardsPage = lazy(() => import('../features/tables/QrCardsPage'));
const StaffPage = lazy(() => import('../features/admin/StaffPage'));
const PrintingPage = lazy(() => import('../features/admin/PrintingPage'));
const ReportsPage = lazy(() => import('../features/admin/ReportsPage'));
const AuditPage = lazy(() => import('../features/admin/AuditPage'));
const StaffGate = lazy(() => import('../features/staff/StaffGate'));

/** Someone switched person or the device was cancelled: show the way in again. */
function onError(error: Error) {
  if (error instanceof ApiProblem && error.code === 'not_signed_in') {
    void client.invalidateQueries({ queryKey: ['door'] });
  }
}

const client = new QueryClient({
  queryCache: new QueryCache({ onError }),
  mutationCache: new MutationCache({ onError }),
  defaultOptions: {
    queries: {
      // Live updates say when something changed, so there is no need to ask
      // again just because a screen was opened.
      staleTime: 60_000,
      // The server's "no" is final. Only a missing answer is worth repeating.
      retry: (count, error) => !(error instanceof ApiProblem && error.status < 500) && count < 2,
    },
  },
});

export default function App() {
  return (
    <QueryClientProvider client={client}>
      <Suspense fallback={<div aria-busy="true" className="min-h-screen bg-cream" />}>
        <Routes>
          <Route path="/t/:qrKey" element={<ScanPage />} />
          <Route path="/menu" element={<MenuPage />} />
          <Route element={<StaffGate />}>
            <Route path="/staff" element={<Navigate to="/counter" replace />} />
            <Route path="/counter" element={<CounterPage />} />
            <Route path="/kitchen" element={<KitchenPage />} />
            <Route path="/admin/settings" element={<SettingsPage />} />
            <Route path="/counter/qr-cards" element={<QrCardsPage />} />
            <Route path="/admin/tables" element={<TablesPage />} />
            <Route path="/admin/staff" element={<StaffPage />} />
            <Route path="/admin/printing" element={<PrintingPage />} />
            <Route path="/admin/reports" element={<ReportsPage />} />
            <Route path="/admin/audit" element={<AuditPage />} />
          </Route>
          <Route path="*" element={<Navigate to="/menu" replace />} />
        </Routes>
      </Suspense>
    </QueryClientProvider>
  );
}
