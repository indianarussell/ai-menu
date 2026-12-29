import { Navigate, Route, Routes } from 'react-router-dom';
import MenuPage from './pages/MenuPage.jsx';
import CounterPage from './pages/CounterPage.jsx';

export default function App() {
  return (
    <Routes>
      <Route path="/" element={<Navigate to="/menu" replace />} />
      <Route path="/menu" element={<MenuPage />} />
      <Route path="/counter" element={<CounterPage />} />
      <Route path="*" element={<Navigate to="/menu" replace />} />
    </Routes>
  );
}
