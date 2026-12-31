import { lazy, Suspense } from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { Navigate, Route, Routes } from 'react-router-dom';
import { ApiProblem } from '../api/client';

// One download per kind of visitor. A diner never loads the staff screens.
const MenuPage = lazy(() => import('../features/guest-menu/MenuPage'));
const CounterPage = lazy(() => import('../features/order-board/CounterPage'));
const SettingsPage = lazy(() => import('../features/admin/SettingsPage'));

const client = new QueryClient({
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
          <Route path="/menu" element={<MenuPage />} />
          <Route path="/counter" element={<CounterPage />} />
          <Route path="/admin/settings" element={<SettingsPage />} />
          <Route path="*" element={<Navigate to="/menu" replace />} />
        </Routes>
      </Suspense>
    </QueryClientProvider>
  );
}
