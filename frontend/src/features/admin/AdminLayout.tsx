import { useEffect, type ReactNode } from 'react';
import { Link, NavLink } from 'react-router-dom';
import { ArrowLeft } from 'lucide-react';
import { useOutlet } from '../../api/queries';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { peopleTexts } from '../../i18n/people';
import { printingTexts } from '../../i18n/printing';
import { staffTexts } from '../../i18n/staff';
import { useMe } from '../staff/me';

const PAGES = [
  { to: '/admin/settings', label: 'navSettings' },
  { to: '/admin/tables', label: 'navTables' },
  { to: '/admin/staff', label: 'navStaff' },
  { to: '/admin/printing', label: 'nav' },
  { to: '/admin/reports', label: 'navReports' },
  { to: '/admin/audit', label: 'navLog' },
] as const;

type Props = { title: string; hint: string; toast: string | null; children: ReactNode };

/** The frame around the owner's pages. */
export default function AdminLayout({ title, hint, toast, children }: Props) {
  const t = useTexts(staffTexts);
  const people = useTexts(peopleTexts);
  const money = useTexts(moneyTexts);
  const printing = useTexts(printingTexts);
  const { can } = useMe();
  const { data: outlet } = useOutlet();

  useEffect(() => {
    document.title = outlet ? `${outlet.name} · ${title}` : title;
  }, [outlet, title]);

  return (
    <div className="min-h-screen bg-cream text-espresso">
      <header className="sticky top-0 z-30 border-b border-line bg-white/95 backdrop-blur-md">
        <div className="mx-auto max-w-3xl space-y-3 px-4 py-3.5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h1 className="font-display text-xl font-semibold">{title}</h1>
              <p className="text-[12px] text-muted">{hint}</p>
            </div>
            <Link
              to="/counter"
              className="inline-flex items-center gap-1.5 rounded-full border border-line bg-white px-3 py-1.5 text-[12px] font-semibold hover:bg-sand"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              {t('backToBoard')}
            </Link>
          </div>
          <nav className="flex flex-wrap gap-1.5">
            {PAGES.map(({ to, label }) => (
              <NavLink
                key={to}
                to={to}
                className={({ isActive }) =>
                  `rounded-full px-3 py-1.5 text-[12px] font-semibold transition ${
                    isActive
                      ? 'bg-espresso text-white'
                      : 'border border-line bg-white text-muted hover:text-espresso'
                  }`
                }
              >
                {label === 'navReports' ? money(label) : label === 'nav' ? printing(label) : people(label)}
              </NavLink>
            ))}
          </nav>
        </div>
      </header>

      <main className="mx-auto max-w-3xl space-y-4 px-4 py-5">
        {can('manage_outlet') ? (
          children
        ) : (
          <p className="rounded-3xl border border-dashed border-line bg-white px-6 py-14 text-center text-[14px] font-medium">
            {people('notAllowed')}
          </p>
        )}
      </main>

      {toast && (
        <div
          role="status"
          className="pointer-events-none fixed left-1/2 top-20 z-50 -translate-x-1/2"
        >
          <div className="animate-slide-up rounded-full bg-espresso px-4 py-2 text-[12px] font-semibold text-white shadow-lg">
            {toast}
          </div>
        </div>
      )}
    </div>
  );
}

export function Section({
  title,
  hint,
  action,
  children,
}: {
  title: string;
  hint?: string;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="space-y-3 rounded-2xl border border-line bg-white p-5">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div>
          <h2 className="font-display text-lg font-semibold">{title}</h2>
          {hint && <p className="mt-0.5 text-[12px] text-muted">{hint}</p>}
        </div>
        {action}
      </div>
      {children}
    </section>
  );
}
