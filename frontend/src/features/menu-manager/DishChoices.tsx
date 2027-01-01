import { Plus, X } from 'lucide-react';
import type { ComboSlot, DishInput, Menu } from '../../api/client';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { needsChoice } from '../../shared/choices';
import { Field, INPUT, PLAIN } from '../staff/StaffCard';
import ChoiceRows, { type ChoiceRow } from './ChoiceRows';

const CARD = 'space-y-3 rounded-2xl border border-[#E8DFD2] bg-white p-3.5';

const Pill = ({ name, isOn, onTap }: { name: string; isOn: boolean; onTap: () => void }) => (
  <button
    type="button"
    aria-pressed={isOn}
    onClick={onTap}
    className={`rounded-full border px-3 py-1 text-[12px] font-medium transition ${
      isOn
        ? 'border-espresso bg-espresso text-white'
        : 'border-[#E6DDD0] bg-[#FAF7F2] text-[#5D5148] hover:border-terracotta/50'
    }`}
  >
    {name}
  </button>
);

const toggle = (list: string[], id: string) =>
  list.includes(id) ? list.filter((other) => other !== id) : [...list, id];

type Props = {
  /** Empty for a new dish. */
  dishId: string | undefined;
  menu: Menu;
  draft: DishInput;
  sizes: ChoiceRow[];
  onSizes: (sizes: ChoiceRow[]) => void;
  onChange: (update: Partial<DishInput>) => void;
};

/** The editor's cards for what a diner can choose, where it is made, and its other names. */
export default function DishChoices({ dishId, menu, draft, sizes, onSizes, onChange }: Props) {
  const t = useTexts(kitchenTexts);
  const { optionGroupIds = [], combo = [], nameIn = {}, descriptionIn = {} } = draft;
  // The server allows only dishes that ask nothing, because nobody would ask the diner.
  const parts = menu.dishes.filter(
    (dish) => dish.id !== dishId && dish.combo.length === 0 && !needsChoice(dish, menu),
  );
  const changeSlot = (index: number, next: Partial<ComboSlot>) =>
    onChange({ combo: combo.map((slot, i) => (i === index ? { ...slot, ...next } : slot)) });

  return (
    <>
      <div className={CARD}>
        <p className="text-[12px] font-semibold text-[#3B312A]">{t('choicesTitle')}</p>
        <Field label={t('station')}>
          <select
            value={draft.stationId ?? ''}
            onChange={(e) => onChange({ stationId: e.target.value || null })}
            className={INPUT}
          >
            <option value="">{t('kitchen')}</option>
            {menu.stations.map(({ id, name }) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </select>
        </Field>
        <div className="space-y-2">
          <p className="text-[12px] font-semibold text-[#3B312A]">{t('sizes')}</p>
          <ChoiceRows
            rows={sizes}
            nameLabel={t('sizeName')}
            priceLabel={t('sizePrice')}
            addLabel={t('addSize')}
            onChange={onSizes}
          />
        </div>
        <div className="space-y-2">
          <p className="text-[12px] font-semibold text-[#3B312A]">{t('attach')}</p>
          {menu.optionGroups.length === 0 ? (
            <p className="text-[11px] text-muted">{t('noGroups')}</p>
          ) : (
            <div className="flex flex-wrap gap-1.5">
              {menu.optionGroups.map(({ id, name }) => (
                <Pill
                  key={id}
                  name={name}
                  isOn={optionGroupIds.includes(id)}
                  onTap={() => onChange({ optionGroupIds: toggle(optionGroupIds, id) })}
                />
              ))}
            </div>
          )}
        </div>
      </div>

      <div className={CARD}>
        <div>
          <p className="text-[12px] font-semibold text-[#3B312A]">{t('combo')}</p>
          <p className="mt-0.5 text-[11px] text-muted">{t('comboHint')}</p>
        </div>
        {combo.map((slot, index) => (
          <div key={index} className="space-y-2 rounded-xl border border-line bg-cream p-2.5">
            <div className="flex items-center gap-2">
              <input
                type="text"
                required
                maxLength={60}
                value={slot.name}
                aria-label={t('partName')}
                placeholder={t('partName')}
                onChange={(e) => changeSlot(index, { name: e.target.value })}
                className={INPUT}
              />
              <button
                type="button"
                aria-label={t('removeRow', { name: slot.name || t('partName') })}
                onClick={() => onChange({ combo: combo.filter((_, i) => i !== index) })}
                className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-[#FDECEC] hover:text-[#B42323]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="grid grid-cols-2 gap-2">
              {(['ms', 'zh'] as const).map((language) => (
                <input
                  key={language}
                  type="text"
                  maxLength={60}
                  value={slot.nameIn?.[language] ?? ''}
                  aria-label={t(language === 'ms' ? 'nameMs' : 'nameZh')}
                  placeholder={t(language === 'ms' ? 'nameMs' : 'nameZh')}
                  onChange={(e) =>
                    changeSlot(index, { nameIn: { ...slot.nameIn, [language]: e.target.value } })
                  }
                  className={INPUT}
                />
              ))}
            </div>
            <p className="text-[11px] font-semibold text-muted">{t('partDishes')}</p>
            <div className="flex flex-wrap gap-1.5">
              {parts.map(({ id, name }) => (
                <Pill
                  key={id}
                  name={name}
                  isOn={slot.dishIds.includes(id)}
                  onTap={() => changeSlot(index, { dishIds: toggle(slot.dishIds, id) })}
                />
              ))}
            </div>
          </div>
        ))}
        <button
          type="button"
          onClick={() => onChange({ combo: [...combo, { name: '', dishIds: [] }] })}
          className={PLAIN}
        >
          <Plus className="h-3.5 w-3.5" />
          {t('addPart')}
        </button>
      </div>

      <div className={CARD}>
        <div>
          <p className="text-[12px] font-semibold text-[#3B312A]">{t('translations')}</p>
          <p className="mt-0.5 text-[11px] text-muted">{t('translationsHint')}</p>
        </div>
        {(['ms', 'zh'] as const).map((language) => (
          <div key={language} className="space-y-3">
            <Field label={t(language === 'ms' ? 'nameMs' : 'nameZh')}>
              <input
                type="text"
                lang={language}
                maxLength={120}
                value={nameIn[language] ?? ''}
                onChange={(e) => onChange({ nameIn: { ...nameIn, [language]: e.target.value } })}
                className={INPUT}
              />
            </Field>
            <Field label={t(language === 'ms' ? 'descriptionMs' : 'descriptionZh')}>
              <textarea
                rows={2}
                lang={language}
                maxLength={1000}
                value={descriptionIn[language] ?? ''}
                onChange={(e) =>
                  onChange({ descriptionIn: { ...descriptionIn, [language]: e.target.value } })
                }
                className={INPUT}
              />
            </Field>
          </div>
        ))}
      </div>
    </>
  );
}
