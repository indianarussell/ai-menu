import { useState, type FormEvent } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Check, Plus } from 'lucide-react';
import { request, type Category, type Names, type PayMethod, type Settings } from '../../api/client';
import { useMenu } from '../../api/queries';
import { problemText, useSettings, useStaffChange } from '../../api/staff';
import { LANGUAGES, useLanguage, useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { moneyTexts } from '../../i18n/money';
import { tableTexts } from '../../i18n/tables';
import { staffTexts, type StaffText } from '../../i18n/staff';
import { parseSen } from '../../shared/money';
import { useToast } from '../../shared/useToast';
import { Field, INPUT, PRIMARY } from '../staff/StaffCard';
import AdminLayout, { Section } from './AdminLayout';
import Stations from './Stations';

const TABLE_RULES = ['staffOpenTables', 'cleaningStep'] as const;
const BILL_RULES = ['pricesIncludeTax', 'serviceChargeOnTakeaway'] as const;
const METHODS: PayMethod[] = ['cash', 'card', 'duitnow_qr', 'e_wallet'];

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
  const tables = useTexts(tableTexts);
  const kitchen = useTexts(kitchenTexts);
  const money = useTexts(moneyTexts);
  const [draft, setDraft] = useState(() => toDraft(settings));
  const [rules, setRules] = useState({
    staffOpenTables: settings.staffOpenTables,
    cleaningStep: settings.cleaningStep,
    kitchenUsesScreen: settings.kitchenUsesScreen,
    kitchenLanguage: settings.kitchenLanguage,
    pricesIncludeTax: settings.pricesIncludeTax,
    serviceChargeOnTakeaway: settings.serviceChargeOnTakeaway,
    roundedMethods: settings.roundedMethods,
  });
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
    save.mutate({ ...next, ...rules }, {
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
      <Section title={money('roundingSection')}>
        {BILL_RULES.map((rule) => (
          <label key={rule} className="flex cursor-pointer items-start gap-2.5 text-[13px] font-semibold">
            <input
              type="checkbox"
              checked={rules[rule]}
              onChange={(e) => setRules((before) => ({ ...before, [rule]: e.target.checked }))}
              className="mt-0.5 h-4 w-4 accent-[#C2532B]"
            />
            <span>
              {money(rule)}
              <span className="mt-0.5 block text-[12px] font-normal text-muted">{money(`${rule}Hint`)}</span>
            </span>
          </label>
        ))}
        <fieldset>
          <legend className="text-[13px] font-semibold">{money('roundedMethods')}</legend>
          <p className="mt-0.5 text-[12px] text-muted">{money('roundedMethodsHint')}</p>
          <div className="mt-2 flex flex-wrap gap-x-5 gap-y-2">
            {METHODS.map((method) => (
              <label key={method} className="flex cursor-pointer items-center gap-2 text-[13px] font-medium">
                <input
                  type="checkbox"
                  checked={rules.roundedMethods.includes(method)}
                  onChange={(e) =>
                    setRules((before) => ({
                      ...before,
                      roundedMethods: METHODS.filter((other) =>
                        other === method ? e.target.checked : before.roundedMethods.includes(other),
                      ),
                    }))
                  }
                  className="h-4 w-4 accent-[#C2532B]"
                />
                {money(method)}
              </label>
            ))}
          </div>
        </fieldset>
      </Section>
      <Section title={t('weatherSection')} hint={t('weatherHint')}>
        <div className="grid gap-3 sm:grid-cols-3">
          <Field label={t('locationLabel')}>{input('locationLabel')}</Field>
          <Field label={t('latitude')}>{input('latitude')}</Field>
          <Field label={t('longitude')}>{input('longitude')}</Field>
        </div>
      </Section>
      <Section title={tables('settingsSection')}>
        {TABLE_RULES.map((rule) => (
          <label key={rule} className="flex cursor-pointer items-start gap-2.5 text-[13px] font-semibold">
            <input
              type="checkbox"
              checked={rules[rule]}
              onChange={(e) => setRules((before) => ({ ...before, [rule]: e.target.checked }))}
              className="mt-0.5 h-4 w-4 accent-[#C2532B]"
            />
            <span>
              {tables(rule)}
              <span className="mt-0.5 block text-[12px] font-normal text-muted">
                {tables(`${rule}Hint`)}
              </span>
            </span>
          </label>
        ))}
      </Section>
      <Section title={kitchen('settingsSection')}>
        <label className="flex cursor-pointer items-start gap-2.5 text-[13px] font-semibold">
          <input
            type="checkbox"
            checked={rules.kitchenUsesScreen}
            onChange={(e) => setRules((before) => ({ ...before, kitchenUsesScreen: e.target.checked }))}
            className="mt-0.5 h-4 w-4 accent-[#C2532B]"
          />
          <span>
            {kitchen('usesScreen')}
            <span className="mt-0.5 block text-[12px] font-normal text-muted">
              {kitchen('usesScreenHint')}
            </span>
          </span>
        </label>
        <Field label={kitchen('ticketLanguage')} hint={kitchen('ticketLanguageHint')}>
          <select
            value={rules.kitchenLanguage}
            onChange={(e) =>
              setRules((before) => ({
                ...before,
                kitchenLanguage: e.target.value as Settings['kitchenLanguage'],
              }))
            }
            className={INPUT}
          >
            {LANGUAGES.map(({ code, label }) => (
              <option key={code} value={code}>
                {label}
              </option>
            ))}
          </select>
        </Field>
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
  const kitchen = useTexts(kitchenTexts);
  const [name, setName] = useState(category?.name ?? '');
  const [nameIn, setNameIn] = useState({ ms: '', zh: '', ...category?.nameIn });
  const isSame =
    name === category?.name &&
    nameIn.ms === (category.nameIn?.ms ?? '') &&
    nameIn.zh === (category.nameIn?.zh ?? '');
  const save = useStaffChange('menu', (body: { name: string; nameIn: Names }) =>
    category
      ? request(`/menu/categories/${category.id}`, { method: 'PUT', body })
      : request('/menu/categories', { method: 'POST', body }),
  );

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    save.mutate(
      { name, nameIn },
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
    <form onSubmit={handleSubmit} className="space-y-2">
      <div className="flex gap-2">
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
        disabled={save.isPending || !name.trim() || isSame}
        className="inline-flex shrink-0 items-center gap-1 rounded-xl border border-line bg-cream px-4 text-[12px] font-semibold hover:bg-sand disabled:opacity-50"
      >
        {!category && <Plus className="h-3.5 w-3.5" />}
        {t(category ? 'saveName' : 'addCategory')}
      </button>
      </div>
      {category && (
        <div className="grid grid-cols-2 gap-2">
          {(['ms', 'zh'] as const).map((code) => (
            <input
              key={code}
              type="text"
              lang={code}
              maxLength={60}
              value={nameIn[code]}
              onChange={(e) => setNameIn({ ...nameIn, [code]: e.target.value })}
              aria-label={`${category.name}: ${kitchen(code === 'ms' ? 'nameMs' : 'nameZh')}`}
              placeholder={kitchen(code === 'ms' ? 'nameMs' : 'nameZh')}
              className={INPUT}
            />
          ))}
        </div>
      )}
    </form>
  );
}

export default function SettingsPage() {
  const t = useTexts(staffTexts);
  const { language, choose } = useLanguage();
  const { data: settings, error, refetch } = useSettings();
  const { data: menu } = useMenu();
  const [toast, notify] = useToast(3200);

  return (
    <AdminLayout title={t('settingsTitle')} hint={t('settingsHint')} toast={toast}>
      {settings ? (
        // A newer version starts the form again, so an old one can't be saved over it.
        <SettingsForm key={settings.version} settings={settings} notify={notify} />
      ) : error ? (
        <div className="rounded-3xl border border-dashed border-line bg-white px-6 py-14 text-center">
          <p className="font-display text-lg font-medium">{problemText(error)}</p>
          <button type="button" onClick={() => void refetch()} className={`mt-4 ${PRIMARY}`}>
            {t('tryAgain')}
          </button>
        </div>
      ) : null}

      <Section title={t('categoriesSection')}>
        {menu?.categories.map((category) => (
          <CategoryRow
            key={`${category.id} ${category.name} ${JSON.stringify(category.nameIn)}`}
            category={category}
            notify={notify}
          />
        ))}
        <CategoryRow notify={notify} />
      </Section>

      <Stations stations={menu?.stations ?? []} notify={notify} />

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
    </AdminLayout>
  );
}
