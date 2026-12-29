import { useRef, useState } from 'react';
import {
  Check,
  ImagePlus,
  Pencil,
  Plus,
  RotateCcw,
  Search,
  Sparkles,
  Trash2,
  Upload,
  UtensilsCrossed,
  X,
} from 'lucide-react';
import { formatRM } from '../data/menuItems.js';
import {
  compressImageFile,
  deleteMenuItem,
  resetDemoMenu,
  saveMenuItem,
  toggleItemAvailability,
} from '../services/menuService.js';

const CATEGORIES = ['Mains', 'Sides', 'Drinks', 'Desserts'];
const FEATURE_TAGS = ["Chef's Special", 'Spicy', 'Vegetarian'];

const EMPTY_DRAFT = {
  id: null,
  name: '',
  category: 'Mains',
  price: '',
  prepTime: 10,
  description: '',
  image: '',
  tags: [],
  isBestSeller: false,
  isTodaySpecial: false,
  available: true,
  quickNotes: [],
  addOnRemarks: '',
};

function MenuItemEditorModal({ isOpen, initialItem, onClose, onSaved }) {
  const [draft, setDraft] = useState(() =>
    initialItem
      ? {
          ...EMPTY_DRAFT,
          ...initialItem,
          price: String(initialItem.price ?? ''),
          image: initialItem.image || '',
          tags: [...(initialItem.tags || [])].filter((t) => t !== 'Best Seller'),
          quickNotes: [...(initialItem.quickNotes || [])],
          addOnRemarks: initialItem.addOnRemarks || '',
        }
      : { ...EMPTY_DRAFT }
  );
  const [noteInput, setNoteInput] = useState('');
  const [uploading, setUploading] = useState(false);
  const [error, setError] = useState('');
  const fileRef = useRef(null);

  if (!isOpen) return null;

  const isEditing = Boolean(draft.id);

  function toggleTag(tag) {
    setDraft((prev) => {
      const exists = prev.tags.includes(tag);
      return {
        ...prev,
        tags: exists ? prev.tags.filter((t) => t !== tag) : [...prev.tags, tag],
      };
    });
  }

  function addQuickNote() {
    const cleaned = noteInput.trim();
    if (!cleaned) return;
    if (draft.quickNotes.some((n) => n.toLowerCase() === cleaned.toLowerCase())) {
      setNoteInput('');
      return;
    }
    setDraft((prev) => ({
      ...prev,
      quickNotes: [...prev.quickNotes, cleaned],
    }));
    setNoteInput('');
  }

  function removeQuickNote(note) {
    setDraft((prev) => ({
      ...prev,
      quickNotes: prev.quickNotes.filter((n) => n !== note),
    }));
  }

  async function handleFileChange(e) {
    const file = e.target.files?.[0];
    if (!file) return;
    setError('');
    setUploading(true);
    try {
      const dataUrl = await compressImageFile(file);
      setDraft((prev) => ({ ...prev, image: dataUrl }));
    } catch (err) {
      setError(err.message || 'Failed to load photo.');
    } finally {
      setUploading(false);
      e.target.value = '';
    }
  }

  function handleSubmit(e) {
    e.preventDefault();
    setError('');
    try {
      // Capture any typed-but-unclicked remark chip automatically
      const finalQuickNotes = noteInput.trim()
        ? Array.from(new Set([...draft.quickNotes, noteInput.trim()]))
        : draft.quickNotes;

      const saved = saveMenuItem({
        ...draft,
        price: Number(draft.price),
        prepTime: Number(draft.prepTime) || 10,
        image: draft.image?.trim() || null,
        quickNotes: finalQuickNotes,
      });
      onSaved(saved, isEditing);
      onClose();
    } catch (err) {
      setError(err.message || 'Could not save dish.');
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#1F1916]/50 p-3 backdrop-blur-[2px] sm:p-5">
      <button
        type="button"
        aria-label="Close food editor"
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
              {isEditing ? 'Edit Menu Item' : 'Add New Food / Drink'}
            </h2>
            <p className="text-[12px] text-[#6B5E54]">
              Changes sync live to every customer&apos;s QR menu
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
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
            <label className="mb-2 block text-[12px] font-semibold text-[#3B312A]">
              Dish Photo
            </label>
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center">
              <div className="relative flex h-28 w-full shrink-0 items-center justify-center overflow-hidden rounded-2xl border border-dashed border-[#D8CBB8] bg-[#F6F1E8] sm:w-32">
                {draft.image ? (
                  <>
                    <img
                      src={draft.image}
                      alt="Dish preview"
                      className="h-full w-full object-cover"
                    />
                    <button
                      type="button"
                      onClick={() => setDraft((prev) => ({ ...prev, image: '' }))}
                      aria-label="Remove photo"
                      className="absolute right-1.5 top-1.5 flex h-6 w-6 items-center justify-center rounded-full bg-[#1F1916]/75 text-white hover:bg-[#B42323]"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </>
                ) : (
                  <div className="flex flex-col items-center gap-1 text-[#8C7E72]">
                    <ImagePlus className="h-6 w-6 stroke-[1.5]" />
                    <span className="text-[11px]">No photo</span>
                  </div>
                )}
              </div>

              <div className="flex-1 space-y-2">
                <input
                  ref={fileRef}
                  type="file"
                  accept="image/*"
                  onChange={handleFileChange}
                  className="hidden"
                />
                <button
                  type="button"
                  disabled={uploading}
                  onClick={() => fileRef.current?.click()}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-[#1F1916] px-3.5 py-2 text-[12px] font-semibold text-white transition hover:bg-[#352B26] disabled:opacity-60"
                >
                  <Upload className="h-3.5 w-3.5" />
                  {uploading ? 'Optimizing photo…' : 'Upload Photo'}
                </button>
                <input
                  type="text"
                  value={draft.image.startsWith('data:') ? '' : draft.image}
                  onChange={(e) => setDraft((prev) => ({ ...prev, image: e.target.value }))}
                  placeholder="…or paste an image URL (https://...)"
                  className="w-full rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
                />
                <p className="text-[11px] text-[#8C7E72]">
                  Uploaded photos are auto-resized cleanly for fast mobile loading.
                </p>
              </div>
            </div>
          </div>

          {/* Core Details */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="sm:col-span-2">
              <label className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                Dish Name *
              </label>
              <input
                type="text"
                required
                value={draft.name}
                onChange={(e) => setDraft((prev) => ({ ...prev, name: e.target.value }))}
                placeholder="e.g. Grilled Honey Soy Salmon"
                className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3.5 py-2.5 text-[13px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                Category
              </label>
              <select
                value={draft.category}
                onChange={(e) => setDraft((prev) => ({ ...prev, category: e.target.value }))}
                className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2.5 text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
              >
                {CATEGORIES.map((c) => (
                  <option key={c} value={c}>
                    {c}
                  </option>
                ))}
              </select>
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div>
                <label className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                  Price (RM) *
                </label>
                <input
                  type="number"
                  step="0.10"
                  min="0"
                  required
                  value={draft.price}
                  onChange={(e) => setDraft((prev) => ({ ...prev, price: e.target.value }))}
                  placeholder="18.90"
                  className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2.5 tabular-nums text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
                />
              </div>
              <div>
                <label className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                  Prep (min)
                </label>
                <input
                  type="number"
                  min="1"
                  max="120"
                  value={draft.prepTime}
                  onChange={(e) => setDraft((prev) => ({ ...prev, prepTime: e.target.value }))}
                  className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2.5 tabular-nums text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
                />
              </div>
            </div>

            <div className="sm:col-span-2">
              <label className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                Description / Details
              </label>
              <textarea
                rows={3}
                value={draft.description}
                onChange={(e) => setDraft((prev) => ({ ...prev, description: e.target.value }))}
                placeholder="Describe ingredients, flavour, or serving style…"
                className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3.5 py-2.5 text-[13px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:outline-none"
              />
            </div>
          </div>

          {/* Add-on Remarks & Customer Quick Options */}
          <div className="space-y-3 rounded-2xl border border-[#E8DFD2] bg-white p-3.5">
            <div>
              <label className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                Add-on Remarks (shown on Menu Card)
              </label>
              <input
                type="text"
                value={draft.addOnRemarks}
                onChange={(e) => setDraft((prev) => ({ ...prev, addOnRemarks: e.target.value }))}
                placeholder="e.g. Add fried egg +RM 2.00 · Contains peanuts · Served until 5 PM"
                className="w-full rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-[12px] font-semibold text-[#3B312A]">
                Quick-Tap Remark Chips (for customer notes)
              </label>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={noteInput}
                  onChange={(e) => setNoteInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      addQuickNote();
                    }
                  }}
                  placeholder="e.g. Less spicy, No ice, Extra sauce"
                  className="min-w-0 flex-1 rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
                />
                <button
                  type="button"
                  onClick={addQuickNote}
                  className="inline-flex shrink-0 items-center gap-1 rounded-xl border border-[#DDD1C0] bg-white px-3 py-2 text-[12px] font-semibold text-[#1F1916] hover:bg-[#F2ECE1]"
                >
                  <Plus className="h-3.5 w-3.5" />
                  Add
                </button>
              </div>
              {draft.quickNotes.length > 0 && (
                <div className="mt-2 flex flex-wrap gap-1.5">
                  {draft.quickNotes.map((chip) => (
                    <span
                      key={chip}
                      className="inline-flex items-center gap-1 rounded-full border border-[#E4D6C5] bg-[#FAF5EE] px-2.5 py-1 text-[11px] font-medium text-[#3B312A]"
                    >
                      {chip}
                      <button
                        type="button"
                        onClick={() => removeQuickNote(chip)}
                        aria-label={`Remove ${chip}`}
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
              <p className="mb-2 text-[12px] font-semibold text-[#3B312A]">Tags</p>
              <div className="flex flex-wrap gap-1.5">
                {FEATURE_TAGS.map((tag) => {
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
                      {tag}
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
                  onChange={(e) => setDraft((prev) => ({ ...prev, isBestSeller: e.target.checked }))}
                  className="h-4 w-4 accent-[#C2532B]"
                />
                Best Seller
              </label>
              <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-[#E6DDD0] bg-[#FAF7F2] px-3 py-2 text-[12px] font-semibold text-[#3B312A]">
                <input
                  type="checkbox"
                  checked={draft.isTodaySpecial}
                  onChange={(e) => setDraft((prev) => ({ ...prev, isTodaySpecial: e.target.checked }))}
                  className="h-4 w-4 accent-[#C2532B]"
                />
                Today&apos;s Special
              </label>
              <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-[#C6DFCF] bg-[#EEF7F1] px-3 py-2 text-[12px] font-semibold text-[#26593F]">
                <input
                  type="checkbox"
                  checked={draft.available !== false}
                  onChange={(e) => setDraft((prev) => ({ ...prev, available: e.target.checked }))}
                  className="h-4 w-4 accent-[#2F6449]"
                />
                In Stock
              </label>
            </div>
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2.5 border-t border-[#EAE1D4] bg-white px-5 py-3.5">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-[#DDD1C0] bg-white px-4 py-2.5 text-[13px] font-semibold text-[#3B312A] hover:bg-[#F2ECE1]"
          >
            Cancel
          </button>
          <button
            type="submit"
            className="inline-flex items-center gap-1.5 rounded-xl bg-[#C2532B] px-5 py-2.5 text-[13px] font-semibold text-white shadow-sm hover:bg-[#A4421F]"
          >
            <Check className="h-4 w-4" />
            {isEditing ? 'Save Changes' : 'Add to Live Menu'}
          </button>
        </div>
      </form>
    </div>
  );
}

export default function MenuManagerPanel({ menuItems, onNotify }) {
  const [search, setSearch] = useState('');
  const [catFilter, setCatFilter] = useState('All');
  const [editorOpen, setEditorOpen] = useState(false);
  const [editingItem, setEditingItem] = useState(null);

  const filtered = menuItems.filter((item) => {
    if (catFilter !== 'All' && item.category !== catFilter) return false;
    if (search.trim()) {
      const q = search.toLowerCase();
      const hay = `${item.name} ${item.description} ${item.category} ${item.addOnRemarks || ''}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });

  const soldOutCount = menuItems.filter((i) => i.available === false).length;

  function openNew() {
    setEditingItem(null);
    setEditorOpen(true);
  }

  function openEdit(item) {
    setEditingItem(item);
    setEditorOpen(true);
  }

  function handleDelete(item) {
    if (!window.confirm(`Remove "${item.name}" from the live menu?`)) return;
    deleteMenuItem(item.id);
    onNotify?.(`Removed ${item.name} from menu`);
  }

  function handleToggleStock(item) {
    const updated = toggleItemAvailability(item.id);
    if (updated) {
      onNotify?.(
        updated.available
          ? `${updated.name} marked In Stock`
          : `${updated.name} marked Sold Out on menu`
      );
    }
  }

  return (
    <section className="space-y-4">
      {/* Top Action Strip */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[#E8DFD2] bg-white p-4">
        <div>
          <h2 className="font-display text-xl font-semibold text-[#1F1916]">
            Menu Manager
          </h2>
          <p className="text-[12px] text-[#6B5E54]">
            {menuItems.length} dishes · {soldOutCount} sold out · Every edit updates the customer QR menu immediately
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => {
              if (!window.confirm('Reset menu items back to the default 15 dishes?')) return;
              resetDemoMenu();
              onNotify?.('Menu reset to default 15 dishes');
            }}
            className="inline-flex items-center gap-1.5 rounded-full border border-[#DDD1C0] bg-white px-3.5 py-2 text-[12px] font-semibold text-[#5D5148] hover:text-[#1F1916]"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            Reset Default
          </button>
          <button
            type="button"
            onClick={openNew}
            className="inline-flex items-center gap-1.5 rounded-full bg-[#C2532B] px-4 py-2 text-[12px] font-semibold text-white shadow-sm hover:bg-[#A4421F]"
          >
            <Plus className="h-4 w-4" />
            Add New Food
          </button>
        </div>
      </div>

      {/* Filter & Search Bar */}
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-wrap gap-1.5">
          {['All', ...CATEGORIES].map((cat) => (
            <button
              key={cat}
              type="button"
              onClick={() => setCatFilter(cat)}
              className={`rounded-full px-3 py-1.5 text-[12px] font-semibold transition ${
                catFilter === cat
                  ? 'bg-[#1F1916] text-white'
                  : 'border border-[#E6DDD0] bg-white text-[#5D5148] hover:border-[#C2532B]/40'
              }`}
            >
              {cat}
            </button>
          ))}
        </div>

        <div className="relative sm:w-72">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[#8C7E72]" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search menu items..."
            className="w-full rounded-full border border-[#E4D9CB] bg-white py-2 pl-9 pr-4 text-[12px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
          />
        </div>
      </div>

      {/* Dish List Grid */}
      <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2 xl:grid-cols-3">
        {filtered.map((item) => {
          const soldOut = item.available === false;
          return (
            <article
              key={item.id}
              className={`flex gap-3.5 rounded-2xl border bg-white p-3.5 shadow-[0_1px_6px_rgba(31,25,22,0.03)] transition ${
                soldOut ? 'border-[#EBD0CC] bg-[#FDF9F8] opacity-85' : 'border-[#E8DFD2]'
              }`}
            >
              {/* Thumbnail */}
              <div
                className={`relative h-22 w-22 shrink-0 overflow-hidden rounded-xl bg-gradient-to-br ${item.fallbackTint}`}
              >
                {item.image ? (
                  <img
                    src={item.image}
                    alt={item.name}
                    className={`h-full w-full object-cover ${soldOut ? 'grayscale' : ''}`}
                  />
                ) : (
                  <div className="flex h-full w-full items-center justify-center text-[#5A4636]/70">
                    <UtensilsCrossed className="h-6 w-6 stroke-[1.5]" />
                  </div>
                )}
                {soldOut && (
                  <span className="absolute inset-x-0 bottom-0 bg-[#B42323]/90 py-0.5 text-center text-[9px] font-bold uppercase tracking-wide text-white">
                    Sold Out
                  </span>
                )}
              </div>

              {/* Info */}
              <div className="flex min-w-0 flex-1 flex-col">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <h3 className="truncate font-display text-[15px] font-semibold text-[#1F1916]">
                      {item.name}
                    </h3>
                    <p className="text-[11px] font-medium text-[#7D6E62]">
                      {item.category} · {item.prepTime} min
                      {item.isTodaySpecial && (
                        <span className="ml-1.5 inline-flex items-center gap-0.5 text-[#C2532B]">
                          <Sparkles className="h-2.5 w-2.5" /> Special
                        </span>
                      )}
                    </p>
                  </div>
                  <span className="shrink-0 tabular-nums text-[14px] font-bold text-[#1F1916]">
                    {formatRM(item.price)}
                  </span>
                </div>

                {item.addOnRemarks && (
                  <p className="mt-1 line-clamp-1 rounded-md bg-[#FFF5E6] px-2 py-0.5 text-[10px] font-medium text-[#8C5308]">
                    {item.addOnRemarks}
                  </p>
                )}

                {item.quickNotes?.length > 0 && (
                  <p className="mt-1 truncate text-[10px] text-[#8C7E72]">
                    Chips: {item.quickNotes.join(', ')}
                  </p>
                )}

                {/* Controls */}
                <div className="mt-auto flex items-center gap-1.5 pt-2.5">
                  <button
                    type="button"
                    onClick={() => handleToggleStock(item)}
                    className={`rounded-lg border px-2 py-1 text-[11px] font-semibold transition ${
                      soldOut
                        ? 'border-[#C6DFCF] bg-[#E9F3EC] text-[#26593F]'
                        : 'border-[#F0CFCB] bg-[#FDF5F4] text-[#B42323]'
                    }`}
                  >
                    {soldOut ? 'Mark In Stock' : 'Mark Sold Out'}
                  </button>
                  <button
                    type="button"
                    onClick={() => openEdit(item)}
                    className="inline-flex items-center gap-1 rounded-lg border border-[#DDD1C0] bg-white px-2.5 py-1 text-[11px] font-semibold text-[#3B312A] hover:bg-[#F2ECE1]"
                  >
                    <Pencil className="h-3 w-3" />
                    Edit
                  </button>
                  <button
                    type="button"
                    onClick={() => handleDelete(item)}
                    aria-label={`Delete ${item.name}`}
                    className="ml-auto rounded-lg p-1.5 text-[#9A8E83] hover:bg-[#FDECEC] hover:text-[#B42323]"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            </article>
          );
        })}
      </div>

      {/* Add/Edit Modal */}
      {editorOpen && (
        <MenuItemEditorModal
          key={editingItem?.id || 'new'}
          isOpen={editorOpen}
          initialItem={editingItem}
          onClose={() => setEditorOpen(false)}
          onSaved={(saved, wasEdit) =>
            onNotify?.(
              wasEdit
                ? `Updated "${saved.name}" — synced live to /menu`
                : `Added "${saved.name}" to live menu!`
            )
          }
        />
      )}
    </section>
  );
}
