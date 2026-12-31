import { useEffect, useState, type FormEvent, type ReactNode } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Link } from 'react-router-dom';
import { ArrowLeft, Check, Plus } from 'lucide-react';
import { ApiProblem, request, type Category, type Settings } from '../../api/client';
import { useMenu } from '../../api/queries';
import { problemText, useSettings, useSignedOut, useSignIn, useStaffChange } from '../../api/staff';
import { useLiveUpdates } from '../../app/live';
import { LANGUAGES, useLanguage, useTexts } from '../../i18n';
import { staffTexts, type StaffText } from '../../i18n/staff';
import { parseSen } from '../../shared/money';
import { useToast } from '../../shared/useToast';

const INPUT =
  'w-full rounded-xl border border-line bg-white px-3.5 py-2.5 text-[13px] text-espresso focus:border-terracotta focus:outline-none';
const PRIMARY =
  'inline-flex items-center justify-center gap-1.5 rounded-xl bg-terracotta px-5 py-2.5 text-[13px] font-semibold text-white hover:bg-terracotta-dark disabled:opacity-60';

function Section({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <section className="space-y-3 rounded-2xl border border-line bg-white p-5">
      <div>
        <h2 className="font-display text-lg font-semibold">{title}</h2>
        {hint && <p className="mt-0.5 text-[12px] text-muted">{hint}</p>}
      </div>
      {children}
    </section>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="block space-y-1">
      <span className="block text-[12px] font-semibold">{label}</span>
      {children}
    </label>
  );
}

/** Everything as text while it is being typed. */
type Draft = Record<TextKey | RateKey | PlaceKey, string>;
type TextKey = 'name' | 'address' | 'openingHours' | 'receiptNote' | 'locationLabel' | 'sstNumber';
type RateKey = 'foodTaxBp' | 'alcoholTaxBp' | 'serviceChargeBp';
type PlaceKey = 'latitude' | 'longitude';

const toDraft = (settings: Settings): Draft => ({
  name: settings.name,
  address: settings.address,
  openingHours: settings.openingHours,
  receiptNote: settings.receiptNote,
  locationLabel: settings.locationLabel,
  sstNumber: settings.sstNumber,
  foodTaxBp: String(settings.foodTaxBp / 100),
  alcoholTaxBp: String(settings.alcoholTaxBp / 100),
  serviceChargeBp: String(settings.serviceChargeBp / 100),
  latitude: String(settings.latitude),
  longitude: String(settings.longitude),
});

/** Turns the typed text back into settings, or says what can't be read. */
function fromDraft(draft: Draft, before: Settings): Settings | StaffText {
  // "7.5" percent is 750 basis points, the same step as RM 7.50 to 750 sen.
  const rates = [draft.foodTaxBp, draft.alcoholTaxBp, draft.serviceChargeBp].map(parseSen);
  const [foodTaxBp, alcoholTaxBp, serviceChargeBp] = rates;
  if (foodTaxBp == null || alcoholTaxBp == null || serviceChargeBp == null) return 'badRate';
  if (Math.max(foodTaxBp, alcoholTaxBp, serviceChargeBp) > 10_000) return 'badRate';
  const [latitude, longitude] = [draft.latitude, draft.longitude].map((text) =>
    text.trim() ? Number(text) : NaN,
  );
  if (!(Math.abs(latitude ?? NaN) <= 90 && Math.abs(longitude ?? NaN) <= 180)) return 'badPlace';
  return {
    ...before,
    ...draft,
    foodTaxBp,
    alcoholTaxBp,
    serviceChargeBp,
    latitude: latitude ?? 0,
    longitude: longitude ?? 0,
  };
}

type Notify = (message: string) => void;

function SettingsForm({ settings, notify }: { settings: Settings; notify: Notify }) {
  const t = useTexts(staffTexts);
  const [draft, setDraft] = useState(() => toDraft(settings));
  const save = useStaffChange('settings', (input: Settings) =>
    request('/admin/settings', { method: 'PUT', body: input }),
  );
  const client = useQueryClient();

  const input = (key: keyof Draft, extra: { required?: boolean; inputMode?: 'decimal' } = {}) => (
    <input
      type="text"
      value={draft[key]}
      onChange={(e) => setDraft((prev) => ({ ...prev, [key]: e.target.value }))}
      className={INPUT}
      {...extra}
    />
  );

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const next = fromDraft(draft, settings);
    if (typeof next === 'string') {
      notify(t(next));
      return;
    }
    save.mutate(next, {
      onSuccess: () => {
        notify(t('saved'));
        void client.invalidateQueries({ queryKey: ['outlet'] });
      },
      onError: (error) => notify(problemText(error)),
    });
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <Section title={t('outletSection')}>
        <Field label={t('outletName')}>{input('name', { required: true })}</Field>
        <Field label={t('address')}>{input('address')}</Field>
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label={t('openingHours')}>{input('openingHours')}</Field>
          <Field label={t('receiptNote')}>{input('receiptNote')}</Field>
        </div>
      </Section>
      <Section title={t('taxSection')} hint={t('taxHint')}>
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label={t('sstNumber')}>{input('sstNumber')}</Field>
          <Field label={t('serviceChargeRate')}>
            {input('serviceChargeBp', { inputMode: 'decimal' })}
          </Field>
          <Field label={t('foodTax')}>{input('foodTaxBp', { inputMode: 'decimal' })}</Field>
          <Field label={t('alcoholTax')}>{input('alcoholTaxBp', { inputMode: 'decimal' })}</Field>
        </div>
      </Section>
      <Section title={t('weatherSection')} hint={t('weatherHint')}>
        <div className="grid gap-3 sm:grid-cols-3">
          <Field label={t('locationLabel')}>{input('locationLabel')}</Field>
          <Field label={t('latitude')}>{input('latitude')}</Field>
          <Field label={t('longitude')}>{input('longitude')}</Field>
        </div>
      </Section>
      <div className="flex justify-end">
        <button type="submit" disabled={save.isPending} className={PRIMARY}>
          <Check className="h-4 w-4" />
          {t('save')}
        </button>
      </div>
    </form>
  );
}

/** One name with its button: an existing category, or a new one. */
function CategoryRow({ category, notify }: { category?: Category; notify: Notify }) {
  const t = useTexts(staffTexts);
  const [name, setName] = useState(category?.name ?? '');
  const save = useStaffChange('menu', (body: { name: string }) =>
    category
      ? request(`/menu/categories/${category.id}`, { method: 'PUT', body })
      : request('/menu/categories', { method: 'POST', body }),
  );

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    save.mutate(
      { name },
      {
        onSuccess: () => {
          notify(t('categorySaved'));
          if (!category) setName('');
        },
        onError: (error) => notify(problemText(error)),
      },
    );
  }

  return (
    <form onSubmit={handleSubmit} className="flex gap-2">
      <input
        type="text"
        required
        maxLength={60}
        value={name}
        onChange={(e) => setName(e.target.value)}
        aria-label={t(category ? 'categoryName' : 'newCategory')}
        placeholder={t(category ? 'categoryName' : 'newCategory')}
        className={INPUT}
      />
      <button
        type="submit"
        disabled={save.isPending || !name.trim() || name === category?.name}
        className="inline-flex shrink-0 items-center gap-1 rounded-xl border border-line bg-cream px-4 text-[12px] font-semibold hover:bg-sand disabled:opacity-50"
      >
        {!category && <Plus className="h-3.5 w-3.5" />}
        {t(category ? 'saveName' : 'addCategory')}
      </button>
    </form>
  );
}

export default function SettingsPage() {
  const t = useTexts(staffTexts);
  const { language, choose } = useLanguage();
  useLiveUpdates(useQueryClient(), { closeWhenHidden: false });
  const { data: settings, error, refetch } = useSettings();
  const { data: menu } = useMenu();
  const signedOut = useSignedOut((state) => state.signedOut);
  const signIn = useSignIn();
  const [toast, notify] = useToast(3200);

  useEffect(() => {
    document.title = settings ? `${settings.name} · ${t('settings')}` : t('settings');
  }, [settings, t]);

  const needsKey = signedOut || (error instanceof ApiProblem && error.status === 401);

  return (
    <div className="min-h-screen bg-cream text-espresso">
      <header className="sticky top-0 z-30 border-b border-line bg-white/95 backdrop-blur-md">
        <div className="mx-auto flex max-w-3xl flex-wrap items-center justify-between gap-3 px-4 py-3.5">
          <div>
            <h1 className="font-display text-xl font-semibold">{t('settingsTitle')}</h1>
            <p className="text-[12px] text-muted">{t('settingsHint')}</p>
          </div>
          <Link
            to="/counter"
            className="inline-flex items-center gap-1.5 rounded-full border border-line bg-white px-3 py-1.5 text-[12px] font-semibold hover:bg-sand"
          >
            <ArrowLeft className="h-3.5 w-3.5" />
            {t('backToBoard')}
          </Link>
        </div>
      </header>

      <main className="mx-auto max-w-3xl space-y-4 px-4 py-5">
        {settings ? (
          // A newer version starts the form again, so an old one can't be saved over it.
          <SettingsForm key={settings.version} settings={settings} notify={notify} />
        ) : error ? (
          <div className="rounded-3xl border border-dashed border-line bg-white px-6 py-14 text-center">
            <p className="font-display text-lg font-medium">
              {needsKey ? t('signedOut') : problemText(error)}
            </p>
            <button
              type="button"
              onClick={() => void (needsKey ? signIn() : refetch())}
              className={`mt-4 ${PRIMARY}`}
            >
              {t(needsKey ? 'signIn' : 'tryAgain')}
            </button>
          </div>
        ) : null}

        <Section title={t('categoriesSection')}>
          {menu?.categories.map((category) => (
            <CategoryRow key={`${category.id} ${category.name}`} category={category} notify={notify} />
          ))}
          <CategoryRow notify={notify} />
        </Section>

        <Section title={t('languageSection')}>
          <div className="flex flex-wrap gap-2">
            {LANGUAGES.map(({ code, label }) => (
              <button
                key={code}
                type="button"
                lang={code}
                aria-pressed={language === code}
                onClick={() => choose(code)}
                className={`rounded-full border px-4 py-2 text-[12px] font-semibold ${
                  language === code
                    ? 'border-espresso bg-espresso text-white'
                    : 'border-line bg-white hover:bg-sand'
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </Section>
      </main>

      {toast && (
        <div role="status" className="pointer-events-none fixed left-1/2 top-20 z-50 -translate-x-1/2">
          <div className="animate-slide-up rounded-full bg-espresso px-4 py-2 text-[12px] font-semibold text-white shadow-lg">
            {toast}
          </div>
        </div>
      )}
    </div>
  );
}
