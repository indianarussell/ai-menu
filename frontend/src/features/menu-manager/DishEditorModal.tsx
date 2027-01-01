import { useRef, useState, type ChangeEvent, type FormEvent } from 'react';
import { Check, ImagePlus, Plus, Upload, X } from 'lucide-react';
import { ApiProblem, request, type Dish, type DishInput, type HalalStatus, type Menu, type TaxClass } from '../../api/client';
import { problemText, useStaffChange } from '../../api/staff';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { staffTexts } from '../../i18n/staff';
import { parseSen } from '../../shared/money';
import { fromRows, toRows } from './ChoiceRows';
import DishChoices from './DishChoices';
import { PhotoProblem, uploadPhoto } from './photo';

/** The stored words are English. Only what staff see is translated. */
const FEATURE_TAGS = [
  { tag: "Chef's Special", label: 'tagSpecial' },
  { tag: 'Spicy', label: 'tagSpicy' },
  { tag: 'Vegetarian', label: 'tagVegetarian' },
] as const;
const HALAL: HalalStatus[] = ['unspecified', 'certified', 'muslim_friendly', 'non_halal'];
const TAX_CLASSES: TaxClass[] = ['fnb', 'alcohol_tobacco', 'none'];

const NEW_DISH: DishInput = {
  categoryId: '',
  name: '',
  description: '',
  priceSen: 0,
  prepMinutes: 10,
  tags: [],
  aliases: [],
  noteChips: [],
  remarks: '',
  allergens: null,
  halalStatus: 'unspecified',
  taxClass: 'fnb',
  weatherMoods: [],
  photoUrl: null,
  icon: 'fries',
  tint: ['#F6E1C8', '#E9B996'],
  isBestSeller: false,
  isTodaySpecial: false,
};

const splitList = (text: string) =>
  text.split(',').map((part) => part.trim()).filter(Boolean);

type Props = {
  /** Empty for a new dish. */
  dish: Dish | null;
  menu: Menu;
  onClose: () => void;
  onSaved: (name: string, wasEdit: boolean) => void;
  /** Someone else saved this dish while the editor was open. */
  onStale: () => void;
};

export default function DishEditorModal({ dish, menu, onClose, onSaved, onStale }: Props) {
  const t = useTexts(staffTexts);
  const kitchen = useTexts(kitchenTexts);
  const { categories } = menu;
  const isEditing = dish !== null;
  const [draft, setDraft] = useState<DishInput>(() => {
    if (!dish) return { ...NEW_DISH, categoryId: categories[0]?.id ?? '' };
    const { id: _id, isAvailable: _isAvailable, portionsLeft: _portionsLeft, ...details } = dish;
    return details;
  });
  // Typed as text, so "18." and "" are allowed while typing.
  const [price, setPrice] = useState(dish ? (dish.priceSen / 100).toFixed(2) : '');
  const [sizes, setSizes] = useState(() => toRows(dish?.sizes ?? []));
  const [prep, setPrep] = useState(String(draft.prepMinutes));
  const [allergens, setAllergens] = useState(dish?.allergens?.join(', ') ?? '');
  const [checked, setChecked] = useState(Array.isArray(dish?.allergens));
  const [inStock, setInStock] = useState(dish?.isAvailable ?? true);
  const [noteInput, setNoteInput] = useState('');
  const [uploading, setUploading] = useState(false);
  const [error, setError] = useState('');
  const fileRef = useRef<HTMLInputElement>(null);

  const change = (update: Partial<DishInput>) => setDraft((prev) => ({ ...prev, ...update }));
  const { mutate, isPending } = useStaffChange('menu', (input: DishInput) =>
    dish
      ? request(`/menu/items/${dish.id}`, { method: 'PUT', body: input })
      : request('/menu/items', { method: 'POST', body: input }),
  );

  function toggleTag(tag: string) {
    change({
      tags: draft.tags.includes(tag)
        ? draft.tags.filter((other) => other !== tag)
        : [...draft.tags, tag],
    });
  }

  /** The chips with whatever is still in the box, without a second copy. */
  function chipsWithInput() {
    const chip = noteInput.trim();
    const known = draft.noteChips.some((other) => other.toLowerCase() === chip.toLowerCase());
    return chip && !known ? [...draft.noteChips, chip] : draft.noteChips;
  }

  function addQuickNote() {
    change({ noteChips: chipsWithInput() });
    setNoteInput('');
  }

  async function handleFileChange(e: ChangeEvent<HTMLInputElement>) {
    const input = e.target;
    const file = input.files?.[0];
    if (!file) return;
    setError('');
    setUploading(true);
    try {
      change({ photoUrl: await uploadPhoto(file) });
    } catch (problem) {
      setError(problem instanceof PhotoProblem ? t('photoFailed') : problemText(problem));
    } finally {
      setUploading(false);
      input.value = '';
    }
  }

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const sizesWithPrices = fromRows(sizes);
    const priceSen = sizesWithPrices?.length
      ? Math.min(...sizesWithPrices.map((size) => size.priceSen))
      : parseSen(price);
    if (priceSen === null || !sizesWithPrices) {
      setError(t('badPrice'));
      return;
    }
    setError('');
    mutate(
      {
        ...draft,
        priceSen,
        sizes: sizesWithPrices,
        prepMinutes: Number(prep) || 10,
        photoUrl: draft.photoUrl?.trim() || null,
        noteChips: chipsWithInput(),
        allergens: checked ? splitList(allergens) : null,
        // Left out unless it was touched: the dish may have sold out since.
        ...(inStock !== (dish?.isAvailable ?? true) && { isAvailable: inStock }),
      },
      {
        onSuccess: () => {
          onSaved(draft.name, isEditing);
          onClose();
        },
        onError: (problem) => {
          if (problem instanceof ApiProblem && problem.code === 'version_conflict') onStale();
          else setError(problemText(problem));
        },
      },
    );
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#1F1916]/50 p-3 backdrop-blur-[2px] sm:p-5">
      <button
        type="button"
        aria-label={t('closeEditor')}
        onClick={onClose}
        className="absolute inset-0 cursor-default"
      />

      <form
        onSubmit={handleSubmit}
        className="animate-slide-up relative z-10 flex max-h-[92vh] w-full max-w-xl flex-col overflow-hidden rounded-3xl bg-[#FAF7F2] shadow-2xl"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-[#EAE1D4] bg-white px-5 py-4">
          <div>
            <h2 className="font-display text-xl font-semibold text-[#1F1916]">
              {t(isEditing ? 'editItem' : 'addItem')}
            </h2>
            <p className="text-[12px] text-[#6B5E54]">
              {t('editorHint')}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('close')}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] hover:bg-[#E6DDD0]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Form Body */}
        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {error && (
            <div className="rounded-xl border border-[#F2C7C7] bg-[#FDF4F4] px-3.5 py-2.5 text-[12px] font-medium text-[#B42323]">
              {error}
            </div>
          )}

          {/* Photo Upload + Preview */}
          <div className="rounded-2xl border border-[#E8DFD2] bg-white p-3.5">
            <p className="mb-2 block text-[12px] font-semibold text-[#3B312A]">
              {t('photo')}
            </p>
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center">
              <div className="relative flex h-28 w-full shrink-0 items-center justify-center overflow-hidden rounded-2xl border border-dashed border-[#D8CBB8] bg-[#F6F1E8] sm:w-32">
                {draft.photoUrl ? (
                  <>
                    <img
                      src={draft.photoUrl}
                      alt={t('photoPreview')}
                      className="h-full w-full object-cover"
                    />
                    <button
                      type="button"
                      onClick={() => change({ photoUrl: null })}
                      aria-label={t('removePhoto')}
                      className="absolute right-1.5 top-1.5 flex h-6 w-6 items-center justify-center rounded-full bg-[#1F1916]/75 text-white hover:bg-[#B42323]"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </>
                ) : (
                  <div className="flex flex-col items-center gap-1 text-[#8C7E72]">
                    <ImagePlus className="h-6 w-6 stroke-[1.5]" />
                    <span className="text-[11px]">{t('noPhoto')}</span>
                  </div>
                )}
              </div>

              <div className="flex-1 space-y-2">
                <input
                  ref={fileRef}
                  type="file"
                  accept="image/*"
                  aria-label={t('upload')}
                  onChange={(e) => void handleFileChange(e)}
                  className="hidden"
                />
                <button
                  type="button"
                  disabled={uploading}
                  onClick={() => fileRef.current?.click()}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-[#1F1916] px-3.5 py-2 text-[12px] font-semibold text-white transition hover:bg-[#352B26] disabled:opacity-60"
                >
                  <Upload className="h-3.5 w-3.5" />
                  {t(uploading ? 'uploading' : 'upload')}
                </button>
                <input
                  type="text"
                  value={draft.photoUrl ?? ''}
                  onChange={(e) => change({ photoUrl: e.target.value })}
                  aria-label={t('photoUrl')}
                  placeholder={t('photoUrl')}
                  className="w-full rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
                />
                <p className="text-[11px] text-[#8C7E72]">
                  {t('photoHint')}
                </p>
              </div>
            </div>
          </div>

          {/* Core Details */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="sm:col-span-2">
              <label htmlFor="dish-name" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                {t('dishName')}
              </label>
              <input
                id="dish-name"
                type="text"
                required
                maxLength={120}
                value={draft.name}
                onChange={(e) => change({ name: e.target.value })}
                placeholder={t('dishNamePlaceholder')}
                className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3.5 py-2.5 text-[13px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:outline-none"
              />
            </div>

            <div>
              <label htmlFor="dish-category" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                {t('category')}
              </label>
              <select
                id="dish-category"
                value={draft.categoryId}
                onChange={(e) => change({ categoryId: e.target.value })}
                className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2.5 text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
              >
                {categories.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name}
                  </option>
                ))}
              </select>
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div>
                <label htmlFor="dish-price" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                  {t('price')}
                </label>
                <input
                  id="dish-price"
                  type="text"
                  inputMode="decimal"
                  required={sizes.length === 0}
                  disabled={sizes.length > 0}
                  value={sizes.length > 0 ? '' : price}
                  onChange={(e) => setPrice(e.target.value)}
                  placeholder={sizes.length > 0 ? kitchen('priceFromSizes') : '18.90'}
                  className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2.5 tabular-nums text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none disabled:bg-[#F2ECE1]"
                />
              </div>
              <div>
                <label htmlFor="dish-prep" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                  {t('prep')}
                </label>
                <input
                  id="dish-prep"
                  type="number"
                  min="1"
                  max="120"
                  value={prep}
                  onChange={(e) => setPrep(e.target.value)}
                  className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2.5 tabular-nums text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
                />
              </div>
            </div>

            <div className="sm:col-span-2">
              <label htmlFor="dish-description" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                {t('description')}
              </label>
              <textarea
                id="dish-description"
                rows={3}
                maxLength={1000}
                value={draft.description}
                onChange={(e) => change({ description: e.target.value })}
                placeholder={t('descriptionPlaceholder')}
                className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3.5 py-2.5 text-[13px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:outline-none"
              />
            </div>
          </div>

          {/* Add-on Remarks & Customer Quick Options */}
          <div className="space-y-3 rounded-2xl border border-[#E8DFD2] bg-white p-3.5">
            <div>
              <label htmlFor="dish-remarks" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                {t('remarks')}
              </label>
              <input
                id="dish-remarks"
                type="text"
                maxLength={200}
                value={draft.remarks}
                onChange={(e) => change({ remarks: e.target.value })}
                placeholder={t('remarksPlaceholder')}
                className="w-full rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
              />
            </div>

            <div>
              <label htmlFor="dish-chips" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                {t('chipsLabel')}
              </label>
              <div className="flex gap-2">
                <input
                  id="dish-chips"
                  type="text"
                  maxLength={40}
                  value={noteInput}
                  onChange={(e) => setNoteInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      addQuickNote();
                    }
                  }}
                  placeholder={t('chipsPlaceholder')}
                  className="min-w-0 flex-1 rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
                />
                <button
                  type="button"
                  onClick={addQuickNote}
                  className="inline-flex shrink-0 items-center gap-1 rounded-xl border border-[#DDD1C0] bg-white px-3 py-2 text-[12px] font-semibold text-[#1F1916] hover:bg-[#F2ECE1]"
                >
                  <Plus className="h-3.5 w-3.5" />
                  {t('add')}
                </button>
              </div>
              {draft.noteChips.length > 0 && (
                <div className="mt-2 flex flex-wrap gap-1.5">
                  {draft.noteChips.map((chip) => (
                    <span
                      key={chip}
                      className="inline-flex items-center gap-1 rounded-full border border-[#E4D6C5] bg-[#FAF5EE] px-2.5 py-1 text-[11px] font-medium text-[#3B312A]"
                    >
                      {chip}
                      <button
                        type="button"
                        onClick={() => change({ noteChips: draft.noteChips.filter((other) => other !== chip) })}
                        aria-label={t('removeChip', { name: chip })}
                        className="text-[#8C7E72] hover:text-[#B42323]"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </span>
                  ))}
                </div>
              )}
            </div>
          </div>

          {/* Tags & Availability Toggles */}
          <div className="space-y-3 rounded-2xl border border-[#E8DFD2] bg-white p-3.5">
            <div>
              <p className="mb-2 text-[12px] font-semibold text-[#3B312A]">{t('tags')}</p>
              <div className="flex flex-wrap gap-1.5">
                {FEATURE_TAGS.map(({ tag, label }) => {
                  const active = draft.tags.includes(tag);
                  return (
                    <button
                      key={tag}
                      type="button"
                      onClick={() => toggleTag(tag)}
                      className={`rounded-full border px-3 py-1 text-[12px] font-medium transition ${
                        active
                          ? 'border-[#1F1916] bg-[#1F1916] text-white'
                          : 'border-[#E6DDD0] bg-[#FAF7F2] text-[#5D5148] hover:border-[#C2532B]/50'
                      }`}
                    >
                      {t(label)}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2 border-t border-dashed border-[#EBE2D5] pt-3 sm:grid-cols-3">
              <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-[#E6DDD0] bg-[#FAF7F2] px-3 py-2 text-[12px] font-semibold text-[#3B312A]">
                <input
                  type="checkbox"
                  checked={draft.isBestSeller}
                  onChange={(e) => change({ isBestSeller: e.target.checked })}
                  className="h-4 w-4 accent-[#C2532B]"
                />
                {t('bestSeller')}
              </label>
              <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-[#E6DDD0] bg-[#FAF7F2] px-3 py-2 text-[12px] font-semibold text-[#3B312A]">
                <input
                  type="checkbox"
                  checked={draft.isTodaySpecial}
                  onChange={(e) => change({ isTodaySpecial: e.target.checked })}
                  className="h-4 w-4 accent-[#C2532B]"
                />
                {t('todaySpecial')}
              </label>
              <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-[#C6DFCF] bg-[#EEF7F1] px-3 py-2 text-[12px] font-semibold text-[#26593F]">
                <input
                  type="checkbox"
                  checked={inStock}
                  onChange={(e) => setInStock(e.target.checked)}
                  className="h-4 w-4 accent-[#2F6449]"
                />
                {t('inStock')}
              </label>
            </div>
          </div>

          {/* Halal, allergens and tax */}
          <div className="space-y-3 rounded-2xl border border-[#E8DFD2] bg-white p-3.5">
            <p className="text-[12px] font-semibold text-[#3B312A]">{t('dietTitle')}</p>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label htmlFor="dish-halal" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                  {t('halal')}
                </label>
                <select
                  id="dish-halal"
                  value={draft.halalStatus}
                  onChange={(e) => change({ halalStatus: e.target.value as HalalStatus })}
                  className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2.5 text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
                >
                  {HALAL.map((status) => (
                    <option key={status} value={status}>
                      {t(`halal_${status}`)}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label htmlFor="dish-tax" className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                  {t('taxClass')}
                </label>
                <select
                  id="dish-tax"
                  value={draft.taxClass}
                  onChange={(e) => change({ taxClass: e.target.value as TaxClass })}
                  className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2.5 text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
                >
                  {TAX_CLASSES.map((taxClass) => (
                    <option key={taxClass} value={taxClass}>
                      {t(`tax_${taxClass}`)}
                    </option>
                  ))}
                </select>
              </div>
            </div>
            <p className="text-[11px] text-[#8C7E72]">{t('halalHint')}</p>
            <label className="flex cursor-pointer items-center gap-2 text-[12px] font-semibold text-[#3B312A]">
              <input
                type="checkbox"
                checked={checked}
                onChange={(e) => setChecked(e.target.checked)}
                className="h-4 w-4 accent-[#C2532B]"
              />
              {t('allergensChecked')}
            </label>
            {checked && (
              <input
                type="text"
                value={allergens}
                onChange={(e) => setAllergens(e.target.value)}
                aria-label={t('allergens')}
                placeholder={t('allergensPlaceholder')}
                className="w-full rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
              />
            )}
          </div>

          <DishChoices
            dishId={dish?.id}
            menu={menu}
            draft={draft}
            sizes={sizes}
            onSizes={setSizes}
            onChange={change}
          />
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2.5 border-t border-[#EAE1D4] bg-white px-5 py-3.5">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-[#DDD1C0] bg-white px-4 py-2.5 text-[13px] font-semibold text-[#3B312A] hover:bg-[#F2ECE1]"
          >
            {t('cancel')}
          </button>
          <button
            type="submit"
            disabled={isPending || uploading}
            className="inline-flex items-center gap-1.5 rounded-xl bg-[#C2532B] px-5 py-2.5 text-[13px] font-semibold text-white shadow-sm hover:bg-[#A4421F] disabled:opacity-60"
          >
            <Check className="h-4 w-4" />
            {t(isEditing ? 'saveChanges' : 'addToMenu')}
          </button>
        </div>
      </form>
    </div>
  );
}
