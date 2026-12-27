/**
 * Menu Service Adapter
 * --------------------
 * Manages the restaurant menu (seeded from `src/data/menuItems.js`) with
 * localStorage + BroadcastChannel real-time sync so adding, editing, uploading
 * photos, or marking dishes sold out in `/counter` updates `/menu` instantly.
 *
 * To swap in Supabase or Firebase Firestore later:
 * - Replace `readMenu` / `writeMenu` with DB queries and photo uploads to
 *   Supabase Storage / Firebase Storage (storing the returned URL in `image`).
 * - Replace `BroadcastChannel` inside `subscribeMenu` with realtime listeners.
 */

import { MENU_ITEMS as SEED_MENU_ITEMS } from '../data/menuItems.js';

const STORAGE_KEY = 'kopi_hearth_menu_v1';
const SEEDED_KEY = 'kopi_hearth_menu_seeded_v1';
const CHANNEL_NAME = 'kopi_hearth_menu_channel';

export const CATEGORY_TINTS = {
  Mains: 'from-[#F6E1C8] to-[#E9B996]',
  Sides: 'from-[#F7E8C9] to-[#E3C184]',
  Drinks: 'from-[#F2E0CC] to-[#CFA478]',
  Desserts: 'from-[#F5E0C9] to-[#D9A77A]',
};

export const CATEGORY_ICONS = {
  Mains: 'fries',
  Sides: 'soup',
  Drinks: 'coffee',
  Desserts: 'cake',
};

function getChannel() {
  if (typeof window === 'undefined' || typeof BroadcastChannel === 'undefined') {
    return null;
  }
  if (!window.__kopiHearthMenuChannel) {
    window.__kopiHearthMenuChannel = new BroadcastChannel(CHANNEL_NAME);
  }
  return window.__kopiHearthMenuChannel;
}

function slugify(text) {
  return String(text || 'dish')
    .toLowerCase()
    .trim()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 32);
}

function normalizeItem(item) {
  const category = ['Mains', 'Sides', 'Drinks', 'Desserts'].includes(item.category)
    ? item.category
    : 'Mains';
  const tags = Array.isArray(item.tags) ? Array.from(new Set(item.tags.filter(Boolean))) : [];
  const quickNotes = Array.isArray(item.quickNotes)
    ? item.quickNotes.map((n) => String(n).trim()).filter(Boolean)
    : [];

  return {
    ...item,
    id: item.id || `${slugify(item.name)}-${Date.now().toString(36).slice(-4)}`,
    name: String(item.name || '').trim(),
    category,
    price: Math.round((Number(item.price) || 0) * 100) / 100,
    prepTime: Math.max(1, Math.round(Number(item.prepTime) || 10)),
    description: String(item.description || '').trim(),
    tags,
    aliases: Array.isArray(item.aliases) && item.aliases.length > 0
      ? item.aliases
      : [String(item.name || '').toLowerCase().trim()].filter(Boolean),
    image: item.image || null,
    iconName: item.iconName || CATEGORY_ICONS[category] || 'fries',
    weatherAffinity: Array.isArray(item.weatherAffinity) && item.weatherAffinity.length > 0
      ? item.weatherAffinity
      : ['any'],
    fallbackTint: item.fallbackTint || CATEGORY_TINTS[category] || CATEGORY_TINTS.Mains,
    isBestSeller: Boolean(item.isBestSeller || tags.includes('Best Seller')),
    isTodaySpecial: Boolean(item.isTodaySpecial),
    quickNotes,
    available: item.available !== false,
    addOnRemarks: String(item.addOnRemarks || '').trim(),
  };
}

function ensureInitialized() {
  if (typeof window === 'undefined') return;
  if (!window.localStorage.getItem(SEEDED_KEY)) {
    const seeded = SEED_MENU_ITEMS.map(normalizeItem);
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(seeded));
    window.localStorage.setItem(SEEDED_KEY, 'true');
  }
}

function readMenu() {
  if (typeof window === 'undefined') return SEED_MENU_ITEMS.map(normalizeItem);
  ensureInitialized();
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) && parsed.length > 0
      ? parsed.map(normalizeItem)
      : SEED_MENU_ITEMS.map(normalizeItem);
  } catch {
    return SEED_MENU_ITEMS.map(normalizeItem);
  }
}

function writeMenu(items) {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(items));
  } catch (err) {
    throw new Error(
      err?.name === 'QuotaExceededError'
        ? 'Browser storage is full. Try using a smaller photo or an image URL.'
        : 'Could not save menu changes.'
    );
  }
}

function notify(payload) {
  const channel = getChannel();
  if (channel) channel.postMessage(payload);
  window.dispatchEvent(new CustomEvent('kopi-hearth-menu-updated', { detail: payload }));
}

export function getMenuItems() {
  return readMenu();
}

export function getMenuItemById(id, list) {
  const items = list || readMenu();
  return items.find((item) => item.id === id) || null;
}

export function saveMenuItem(draft) {
  const name = String(draft.name || '').trim();
  if (!name) throw new Error('Dish name is required.');
  if (!Number.isFinite(Number(draft.price)) || Number(draft.price) < 0) {
    throw new Error('Please enter a valid price in RM.');
  }

  const items = readMenu();
  const isUpdate = Boolean(draft.id && items.some((i) => i.id === draft.id));
  const tags = Array.isArray(draft.tags) ? [...draft.tags] : [];
  if (draft.isBestSeller && !tags.includes('Best Seller')) {
    tags.push('Best Seller');
  } else if (!draft.isBestSeller) {
    const idx = tags.indexOf('Best Seller');
    if (idx !== -1) tags.splice(idx, 1);
  }

  const normalized = normalizeItem({
    ...draft,
    id: isUpdate ? draft.id : `${slugify(name)}-${Date.now().toString(36).slice(-4)}`,
    tags,
    isBestSeller: Boolean(draft.isBestSeller),
    isTodaySpecial: Boolean(draft.isTodaySpecial),
  });

  const nextItems = isUpdate
    ? items.map((item) => (item.id === normalized.id ? normalized : item))
    : [normalized, ...items];

  writeMenu(nextItems);
  notify({ type: isUpdate ? 'ITEM_UPDATED' : 'ITEM_ADDED', item: normalized });
  return normalized;
}

export function toggleItemAvailability(itemId) {
  const items = readMenu();
  let updatedItem = null;
  const nextItems = items.map((item) => {
    if (item.id !== itemId) return item;
    updatedItem = { ...item, available: item.available === false };
    return updatedItem;
  });
  if (!updatedItem) return null;
  writeMenu(nextItems);
  notify({ type: 'ITEM_UPDATED', item: updatedItem });
  return updatedItem;
}

export function deleteMenuItem(itemId) {
  const items = readMenu();
  const nextItems = items.filter((item) => item.id !== itemId);
  writeMenu(nextItems);
  notify({ type: 'ITEM_DELETED', itemId });
}

export function resetDemoMenu() {
  if (typeof window === 'undefined') return;
  const seeded = SEED_MENU_ITEMS.map(normalizeItem);
  window.localStorage.setItem(STORAGE_KEY, JSON.stringify(seeded));
  window.localStorage.setItem(SEEDED_KEY, 'true');
  notify({ type: 'MENU_RESET' });
}

export function subscribeMenu(callback) {
  if (typeof window === 'undefined') return () => {};
  const channel = getChannel();

  const emit = (meta = { type: 'SYNC' }) => {
    callback(getMenuItems(), meta);
  };

  const handleBroadcast = (e) => emit(e.data || { type: 'BROADCAST' });
  const handleLocal = (e) => emit(e.detail || { type: 'LOCAL' });
  const handleStorage = (e) => {
    if (e.key === STORAGE_KEY) emit({ type: 'STORAGE' });
  };

  if (channel) channel.addEventListener('message', handleBroadcast);
  window.addEventListener('kopi-hearth-menu-updated', handleLocal);
  window.addEventListener('storage', handleStorage);

  emit({ type: 'INIT' });

  return () => {
    if (channel) channel.removeEventListener('message', handleBroadcast);
    window.removeEventListener('kopi-hearth-menu-updated', handleLocal);
    window.removeEventListener('storage', handleStorage);
  };
}

/**
 * Resizes and compresses an uploaded image file to a compact JPEG data URL
 * so it persists cleanly in localStorage (ready to replace with S3/Supabase upload later).
 */
export function compressImageFile(file, maxSize = 720, quality = 0.78) {
  return new Promise((resolve, reject) => {
    if (!file || !file.type.startsWith('image/')) {
      reject(new Error('Please choose a valid image file (JPG, PNG, or WebP).'));
      return;
    }

    const reader = new FileReader();
    reader.onerror = () => reject(new Error('Could not read image file.'));
    reader.onload = () => {
      const img = new Image();
      img.onerror = () => reject(new Error('Could not decode image file.'));
      img.onload = () => {
        const scale = Math.min(1, maxSize / Math.max(img.width, img.height));
        const width = Math.max(1, Math.round(img.width * scale));
        const height = Math.max(1, Math.round(img.height * scale));
        const canvas = document.createElement('canvas');
        canvas.width = width;
        canvas.height = height;
        const ctx = canvas.getContext('2d');
        ctx.drawImage(img, 0, 0, width, height);
        const dataUrl = canvas.toDataURL('image/jpeg', quality);
        resolve(dataUrl);
      };
      img.src = reader.result;
    };
    reader.readAsDataURL(file);
  });
}
