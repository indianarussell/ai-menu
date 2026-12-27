import { MENU_ITEMS as DEFAULT_MENU_ITEMS, formatRM } from '../data/menuItems.js';
import { calculateOrderTotals } from './orderService.js';

const GEMINI_API_KEY = (import.meta.env.VITE_GEMINI_API_KEY || '').trim();
const GEMINI_MODEL = 'gemini-3.5-flash-lite';
const GEMINI_ENDPOINT = `https://generativelanguage.googleapis.com/v1beta/models/${GEMINI_MODEL}:generateContent`;

export function isGeminiConfigured() {
  return Boolean(GEMINI_API_KEY);
}

export function getInitialAiStatus() {
  return isGeminiConfigured() ? 'gemini-ready' : 'missing-key';
}

function getAllCatalog(passedItems) {
  return Array.isArray(passedItems) && passedItems.length > 0
    ? passedItems
    : DEFAULT_MENU_ITEMS;
}

function getAvailableCatalog(passedItems) {
  return getAllCatalog(passedItems).filter((item) => item.available !== false);
}

function findItemById(id, catalog) {
  return catalog.find((item) => item.id === id) || null;
}

// ---------------------------------------------------------------------------
// Gemini Function Calling Tool Declarations
// ---------------------------------------------------------------------------

const GEMINI_TOOLS = [
  {
    functionDeclarations: [
      {
        name: 'add_to_basket',
        description:
          'Adds one or more IN-STOCK menu items directly into the customer table basket. Call this whenever the customer asks to order, add items, accepts a suggestion, or says things like "I want something spicy and a cold drink" or "Add two of your best sellers".',
        parameters: {
          type: 'OBJECT',
          properties: {
            items: {
              type: 'ARRAY',
              description: 'Exact menu items to add to the basket.',
              items: {
                type: 'OBJECT',
                properties: {
                  menuItemId: {
                    type: 'STRING',
                    description: 'Exact menuItemId from the live menu catalog.',
                  },
                  quantity: {
                    type: 'INTEGER',
                    description: 'Quantity to add (integer >= 1).',
                  },
                  note: {
                    type: 'STRING',
                    description:
                      'Optional short kitchen note requested by customer (e.g. "Less spicy", "No ice", "Less sweet").',
                  },
                },
                required: ['menuItemId', 'quantity'],
              },
            },
          },
          required: ['items'],
        },
      },
      {
        name: 'remove_from_basket',
        description:
          'Removes or reduces the quantity of items currently inside the customer basket. Call this when the customer says "remove the iced tea", "take off the fries", "swap out X for Y", or "I changed my mind about X".',
        parameters: {
          type: 'OBJECT',
          properties: {
            items: {
              type: 'ARRAY',
              description: 'Basket items to remove or decrement.',
              items: {
                type: 'OBJECT',
                properties: {
                  menuItemId: {
                    type: 'STRING',
                    description: 'Exact menuItemId currently in the customer basket.',
                  },
                  quantity: {
                    type: 'INTEGER',
                    description:
                      'Number of units to remove. Omit or set to current quantity to remove the entire line.',
                  },
                },
                required: ['menuItemId'],
              },
            },
          },
          required: ['items'],
        },
      },
      {
        name: 'suggest_dishes',
        description:
          'Displays up to 3 interactive mini-cards inside the chat bubble for dishes you are recommending (when you are NOT auto-adding them to the basket yet).',
        parameters: {
          type: 'OBJECT',
          properties: {
            menuItemIds: {
              type: 'ARRAY',
              description: 'Up to 3 exact IN-STOCK menuItemIds to render as tappable cards.',
              items: { type: 'STRING' },
            },
          },
          required: ['menuItemIds'],
        },
      },
    ],
  },
];

// ---------------------------------------------------------------------------
// Full Context System Prompt (Live Menu + Basket + Weather + Server Persona)
// ---------------------------------------------------------------------------

function buildSystemPrompt({ tableNumber, weather, cartItems, fullCatalog }) {
  const inStockLines = fullCatalog
    .filter((i) => i.available !== false)
    .map((item) => {
      const flags = [];
      if (item.isBestSeller) flags.push('BEST SELLER');
      if (item.isTodaySpecial) flags.push("TODAY'S SPECIAL");
      const meta = [
        `id="${item.id}"`,
        `${item.name}`,
        `category=${item.category}`,
        `price=${formatRM(item.price)}`,
        `prep=${item.prepTime}min`,
        `tags=[${(item.tags || []).join(', ')}]`,
        flags.length ? `flags=[${flags.join(', ')}]` : null,
        `weather=[${(item.weatherAffinity || ['any']).join(', ')}]`,
        item.quickNotes?.length ? `options=[${item.quickNotes.join('; ')}]` : null,
        item.addOnRemarks ? `remarks="${item.addOnRemarks}"` : null,
        `ingredients/desc="${item.description}"`,
      ]
        .filter(Boolean)
        .join(' | ');
      return `- ${meta}`;
    })
    .join('\n');

  const soldOutList = fullCatalog
    .filter((i) => i.available === false)
    .map((i) => `- id="${i.id}" | ${i.name} (CURRENTLY SOLD OUT — DO NOT ADD)`)
    .join('\n');

  const { subtotal, tax, total } = calculateOrderTotals(cartItems || []);
  const basketLines =
    cartItems && cartItems.length > 0
      ? cartItems
          .map(
            (c) =>
              `- id="${c.id}" | ${c.quantity}× ${c.name} (${formatRM(c.price)} ea)${c.note ? ` | note="${c.note}"` : ''}`
          )
          .join('\n') +
        `\nBasket subtotal: ${formatRM(subtotal)} | 6% SST: ${formatRM(tax)} | Total: ${formatRM(total)}`
      : '(Basket is currently empty)';

  const timeLabel = new Date().toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
  });

  return `You are the warm, sharp, attentive human-feeling AI Waiter at Kopi & Hearth, a modern Malaysian-Western café in Kota Samarahan, Sarawak. All dishes are pork-free / halal-friendly unless explicitly noted otherwise.

LIVE CONTEXT:
- Customer: Table ${tableNumber}
- Local Time: ${timeLabel}
- Live Weather: ${weather.condition}, ${weather.tempC}°C${weather.humidity ? `, ${weather.humidity}% humidity` : ''} (${weather.locationLabel})

LIVE MENU (IN STOCK):
${inStockLines}
${soldOutList ? `\nSOLD OUT (NEVER add these — apologize gently and suggest an alternative):\n${soldOutList}\n` : ''}
CUSTOMER'S CURRENT BASKET:
${basketLines}

YOUR PERSONALITY & RULES:
1. Sound like a genuinely attentive, knowledgeable café server: warm, persuasive, natural, and crisp (**2-3 short sentences max** — customers are reading one-handed on their phone).
2. Always quote exact prices in RM (e.g. RM 18.90) and respect budget limits (factor in 6% SST when estimating totals).
3. Weather pairing intuition:
   - Rainy & Cool: lead with Heritage Sarawak Laksa, Spiced Pumpkin & Coconut Soup, Wild Mushroom Truffle Risotto, Hot Ginger Lemongrass Tea, or Warm Pandan Kaya Croissant.
   - Hot & Sunny: lead with Iced Teh Tarik Gula Apong, Iced Yuzu Espresso Tonic, Roasted Chicken & Pesto Melt, or chilled Basque Burnt Cheesecake.
   - Evening Breeze: lead with Nasi Lemak Ayam Berempah, Smoked Duck Aglio Olio, Truffle Parmesan Fries, or Basque Burnt Cheesecake.
4. TOOL USE (CRITICAL):
   - When a customer clearly asks to order, add items, or says things like "I want something spicy and a cold drink", "Add two of your best sellers", or "yes add those", **call \`add_to_basket\`** with the exact \`menuItemId\`, \`quantity\`, and any requested \`note\`.
   - When a customer asks to remove, cancel, or swap an item already in their basket, **call \`remove_from_basket\`** (and \`add_to_basket\` for the replacement if swapping!).
   - When you are recommending dishes WITHOUT adding them yet (e.g., "What's popular?", "Recommend for this weather", "Something veggie under RM 25"), **call \`suggest_dishes\`** with 2-3 exact IN-STOCK \`menuItemIds\` so tappable dish mini-cards appear below your reply.
5. Never invent dish IDs, prices, or unavailable items.`;
}

// ---------------------------------------------------------------------------
// Action Normalization
// ---------------------------------------------------------------------------

function normalizeAddItems(rawItems = [], availableCatalog) {
  const valid = [];
  for (const entry of rawItems) {
    const item = findItemById(entry?.menuItemId, availableCatalog);
    if (!item) continue;
    const qty = Math.max(1, Math.min(20, Math.floor(Number(entry.quantity) || 1)));
    valid.push({
      menuItemId: item.id,
      name: item.name,
      unitPrice: item.price,
      quantity: qty,
      note: typeof entry.note === 'string' ? entry.note.trim() : '',
    });
  }
  return valid;
}

function normalizeRemoveItems(rawItems = [], cartItems = []) {
  const valid = [];
  for (const entry of rawItems) {
    const inCart = cartItems.find((c) => c.id === entry?.menuItemId);
    if (!inCart) continue;
    const reqQty = Number(entry?.quantity);
    const removeQty =
      Number.isFinite(reqQty) && reqQty > 0
        ? Math.min(inCart.quantity, Math.floor(reqQty))
        : inCart.quantity;
    valid.push({
      menuItemId: inCart.id,
      name: inCart.name,
      unitPrice: inCart.price,
      quantity: removeQty,
    });
  }
  return valid;
}

function formatGeminiHistory(history = []) {
  const filtered = history
    .filter((m) => (m.role === 'user' || m.role === 'assistant') && m.text)
    .slice(-10)
    .map((m) => ({
      role: m.role === 'assistant' ? 'model' : 'user',
      parts: [{ text: m.text }],
    }));

  // Gemini expects the conversation history to start with a 'user' turn
  while (filtered.length > 0 && filtered[0].role !== 'user') {
    filtered.shift();
  }
  return filtered;
}

// ---------------------------------------------------------------------------
// Real Gemini 2.5 Flash Call (with Function Calling + 2nd-turn confirmation)
// ---------------------------------------------------------------------------

async function postGemini(body) {
  const res = await fetch(`${GEMINI_ENDPOINT}?key=${encodeURIComponent(GEMINI_API_KEY)}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });

  if (!res.ok) {
    const errText = await res.text().catch(() => '');
    const isKeyError =
      res.status === 401 ||
      res.status === 403 ||
      (res.status === 400 && /api[_\s]?key|invalid|credential/i.test(errText));
    const error = new Error(`Gemini HTTP ${res.status}: ${errText.slice(0, 160)}`);
    error.code = isKeyError ? 'invalid-key' : 'api-error';
    error.status = res.status;
    throw error;
  }
  return res.json();
}

async function callGemini({ userMessage, history, tableNumber, weather, cartItems, fullCatalog }) {
  const availableCatalog = fullCatalog.filter((i) => i.available !== false);
  const systemInstruction = {
    parts: [{ text: buildSystemPrompt({ tableNumber, weather, cartItems, fullCatalog }) }],
  };

  const baseContents = [
    ...formatGeminiHistory(history),
    { role: 'user', parts: [{ text: userMessage }] },
  ];

  const firstPayload = {
    systemInstruction,
    contents: baseContents,
    tools: GEMINI_TOOLS,
    toolConfig: {
      functionCallingConfig: { mode: 'AUTO' },
    },
    generationConfig: {
      temperature: 0.65,
      maxOutputTokens: 420,
    },
  };

  const data = await postGemini(firstPayload);
  const modelContent = data?.candidates?.[0]?.content;
  const parts = modelContent?.parts || [];

  const textParts = [];
  const addedItems = [];
  const removedItems = [];
  let suggestedItemIds = [];
  const functionResponses = [];

  for (const part of parts) {
    if (part.text) textParts.push(part.text.trim());

    if (part.functionCall) {
      const { name, args } = part.functionCall;

      if (name === 'add_to_basket') {
        const valid = normalizeAddItems(args?.items || [], availableCatalog);
        addedItems.push(...valid);
        functionResponses.push({
          functionResponse: {
            ...(part.functionCall.id ? { id: part.functionCall.id } : {}),
            name,
            response: {
              ok: true,
              added: valid.map((v) => ({
                menuItemId: v.menuItemId,
                name: v.name,
                quantity: v.quantity,
                unitPriceRM: v.unitPrice,
                note: v.note,
              })),
            },
          },
        });
      } else if (name === 'remove_from_basket') {
        const valid = normalizeRemoveItems(args?.items || [], cartItems || []);
        removedItems.push(...valid);
        functionResponses.push({
          functionResponse: {
            ...(part.functionCall.id ? { id: part.functionCall.id } : {}),
            name,
            response: {
              ok: true,
              removed: valid.map((v) => ({
                menuItemId: v.menuItemId,
                name: v.name,
                quantity: v.quantity,
              })),
            },
          },
        });
      } else if (name === 'suggest_dishes') {
        const validIds = (args?.menuItemIds || [])
          .filter((id) => findItemById(id, availableCatalog))
          .slice(0, 3);
        suggestedItemIds = Array.from(new Set([...suggestedItemIds, ...validIds]));
        functionResponses.push({
          functionResponse: {
            ...(part.functionCall.id ? { id: part.functionCall.id } : {}),
            name,
            response: { ok: true, shownCardIds: validIds },
          },
        });
      }
    }
  }

  let replyText = textParts.join(' ').trim();

  // If Gemini executed tool(s) without generating accompanying text, send back
  // functionResponse turn so it writes a warm, natural confirmation reply.
  if (!replyText && functionResponses.length > 0 && modelContent) {
    try {
      const followUp = await postGemini({
        systemInstruction,
        contents: [
          ...baseContents,
          modelContent,
          { role: 'user', parts: functionResponses },
        ],
        generationConfig: {
          temperature: 0.6,
          maxOutputTokens: 200,
        },
      });
      const followParts = followUp?.candidates?.[0]?.content?.parts || [];
      replyText = followParts
        .map((p) => p.text || '')
        .join(' ')
        .trim();
    } catch {
      // Fall back to clean deterministic confirmation copy below
    }
  }

  if (!replyText) {
    const bits = [];
    if (addedItems.length > 0) {
      bits.push(
        `Added ${addedItems.map((a) => `${a.quantity}× ${a.name}`).join(', ')} to your Table ${tableNumber} basket.`
      );
    }
    if (removedItems.length > 0) {
      bits.push(
        `Removed ${removedItems.map((r) => `${r.quantity}× ${r.name}`).join(', ')} from your basket.`
      );
    }
    replyText =
      bits.join(' ') ||
      "I'm happy to help you pick something delicious! Let me know your craving, spice level, or budget.";
  }

  return {
    text: replyText,
    addedItems,
    removedItems,
    suggestedItemIds: addedItems.length > 0 ? [] : suggestedItemIds,
    mode: 'gemini-live',
  };
}

// ---------------------------------------------------------------------------
// Demo Mode Fallback (clearly labeled when VITE_GEMINI_API_KEY is missing/invalid)
// ---------------------------------------------------------------------------

const WORD_NUMBERS = { a: 1, an: 1, one: 1, two: 2, three: 3, four: 4, five: 5, six: 6 };

function extractNote(segment) {
  const patterns = [
    /less spicy/i,
    /extra spicy/i,
    /no spicy/i,
    /extra sambal/i,
    /sambal on side/i,
    /no belacan/i,
    /less sweet/i,
    /no sugar/i,
    /less ice/i,
    /no ice/i,
    /no onions?/i,
    /extra lime/i,
    /served hot/i,
    /no nuts/i,
    /extra crispy/i,
    /extra sauce/i,
  ];
  for (const regex of patterns) {
    const m = segment.match(regex);
    if (m) return m[0].replace(/^./, (c) => c.toUpperCase());
  }
  return '';
}

function parseQtyBeforeMatch(text, matchIndex) {
  const prefix = text.slice(Math.max(0, matchIndex - 18), matchIndex).trim().toLowerCase();
  const m = prefix.match(/(\d+|one|two|three|four|five|six|an|a)\s*(?:x|×)?\s*$/);
  if (!m) return 1;
  return Number(m[1]) || WORD_NUMBERS[m[1]] || 1;
}

function parseOrderItemsFromText(lowerText, lastSuggestedIds = [], catalog = DEFAULT_MENU_ITEMS) {
  const found = new Map();
  const note = extractNote(lowerText);
  const clauses = lowerText
    .split(/\s*(?:,|&|\band\b|\bplus\b|\bwith\b)\s*/i)
    .map((s) => s.trim())
    .filter(Boolean);

  for (const clause of clauses) {
    const clauseNote = clauses.length === 1 ? note : extractNote(clause);

    // "two of your best sellers"
    if (/best[\s-]?sellers?/.test(clause) && !clause.includes('main')) {
      const idx = clause.search(/best/);
      const qty = Math.min(3, parseQtyBeforeMatch(clause, idx));
      const bestSellers = catalog.filter((i) => i.isBestSeller).slice(0, qty);
      for (const b of bestSellers) {
        found.set(b.id, { menuItemId: b.id, quantity: 1, note: clauseNote });
      }
      if (bestSellers.length > 0) continue;
    }

    if (/(best[\s-]?sell|most popular|signature|top)\s*(main|dish|food|meal)/.test(clause)) {
      const bestMain =
        findItemById('nasi-lemak-aym', catalog) ||
        catalog.find((i) => i.isBestSeller && i.category === 'Mains') ||
        catalog.find((i) => i.category === 'Mains');
      if (bestMain) {
        found.set(bestMain.id, { menuItemId: bestMain.id, quantity: 1, note: clauseNote });
        continue;
      }
    }

    if (/(something\s+)?spicy/.test(clause) && !/(nasi|laksa|duck|cauliflower)/.test(clause)) {
      const spicy = catalog.find((i) => (i.tags || []).includes('Spicy') && i.category === 'Mains');
      if (spicy) {
        found.set(spicy.id, { menuItemId: spicy.id, quantity: 1, note: clauseNote });
        continue;
      }
    }

    if (/(cold\s*drinks?|iced\s*teas?|cold\s*teas?|teh\s*tarik)/.test(clause)) {
      const idx = clause.search(/(cold|iced|teh)/);
      const qty = parseQtyBeforeMatch(clause, idx);
      const tea = findItemById('iced-teh-tarik-cincau', catalog);
      if (tea) {
        found.set(tea.id, {
          menuItemId: tea.id,
          quantity: (found.get(tea.id)?.quantity || 0) + qty,
          note: clauseNote,
        });
        continue;
      }
    }

    if (/(hot\s*teas?|warm\s*teas?|ginger\s*teas?|lemongrass)/.test(clause)) {
      const idx = clause.search(/(hot|warm|ginger|lemongrass)/);
      const qty = parseQtyBeforeMatch(clause, idx);
      const tea = findItemById('ginger-lemongrass-tea', catalog);
      if (tea) {
        found.set(tea.id, {
          menuItemId: tea.id,
          quantity: (found.get(tea.id)?.quantity || 0) + qty,
          note: clauseNote,
        });
        continue;
      }
    }

    let bestMatch = null;
    for (const item of catalog) {
      const terms = [item.name.toLowerCase(), ...(item.aliases || []).map((a) => a.toLowerCase())];
      for (const term of terms) {
        if (!term) continue;
        const idx = clause.indexOf(term);
        if (idx !== -1 && (!bestMatch || term.length > bestMatch.len)) {
          bestMatch = { item, idx, len: term.length };
        }
      }
    }

    if (bestMatch) {
      const qty = parseQtyBeforeMatch(clause, bestMatch.idx);
      const id = bestMatch.item.id;
      found.set(id, {
        menuItemId: id,
        quantity: (found.get(id)?.quantity || 0) + qty,
        note: clauseNote || found.get(id)?.note || '',
      });
    }
  }

  if (
    found.size === 0 &&
    lastSuggestedIds.length > 0 &&
    /\b(yes|yeah|sure|ok|okay|add them|add those|add that|add it|sounds good|go ahead)\b/.test(lowerText)
  ) {
    for (const id of lastSuggestedIds.slice(0, 3)) {
      if (findItemById(id, catalog)) {
        found.set(id, { menuItemId: id, quantity: 1, note });
      }
    }
  }

  return normalizeAddItems(Array.from(found.values()), catalog);
}

function runDemoFallback({ userMessage, tableNumber, weather, lastSuggestedIds, availableCatalog, cartItems, mode }) {
  const lower = userMessage.toLowerCase().trim();

  // Remove intent in demo mode
  if (/\b(remove|delete|take off|drop|cancel)\b/.test(lower) && cartItems.length > 0) {
    const matches = parseOrderItemsFromText(lower, [], cartItems);
    if (matches.length > 0) {
      const validRemovals = normalizeRemoveItems(matches, cartItems);
      if (validRemovals.length > 0) {
        return {
          text: `Done — I've removed ${validRemovals.map((r) => `${r.quantity}× ${r.name}`).join(', ')} from your Table ${tableNumber} basket.`,
          addedItems: [],
          removedItems: validRemovals,
          suggestedItemIds: [],
          mode,
        };
      }
    }
  }

  // Order / Add intent in demo mode
  const hasOrderVerb = /\b(add|order|give me|get me|i want|i'd like|id like|put|bring|i'll have|ill have|take)\b/.test(lower);
  const hasAccept = lastSuggestedIds.length > 0 && /\b(yes|yeah|sure|sounds good|add them|add those|add that|add it)\b/.test(lower);

  if (hasOrderVerb || hasAccept) {
    const parsedItems = parseOrderItemsFromText(lower, lastSuggestedIds, availableCatalog);
    if (parsedItems.length > 0) {
      const summary = parsedItems.map((a) => `${a.quantity}× ${a.name}${a.note ? ` (${a.note})` : ''}`).join(', ');
      const addTotal = parsedItems.reduce((s, a) => s + a.unitPrice * a.quantity, 0);
      return {
        text: `Added ${summary} (${formatRM(addTotal)}) to your Table ${tableNumber} basket. Ready to send to the kitchen or add a dessert?`,
        addedItems: parsedItems,
        removedItems: [],
        suggestedItemIds: [],
        mode,
      };
    }
  }

  if (/weather|outside|rain|hot|cold|cool|sunny|evening|recommend/.test(lower)) {
    const picks =
      weather.mood === 'rainy'
        ? ['sarawak-laksa', 'roasted-pumpkin-soup', 'ginger-lemongrass-tea']
        : weather.mood === 'hot'
          ? ['iced-yuzu-espresso', 'iced-teh-tarik-cincau', 'sourdough-chicken-melt']
          : ['nasi-lemak-aym', 'smoked-duck-aglio', 'truffle-parmesan-fries'];
    const valid = picks.map((id) => findItemById(id, availableCatalog)).filter(Boolean);
    const list = valid.length > 0 ? valid : availableCatalog.slice(0, 3);
    return {
      text: `For ${weather.condition} (${weather.tempC}°C), these hits the spot! Tap + Add below, or ask me to add them.`,
      addedItems: [],
      removedItems: [],
      suggestedItemIds: list.map((i) => i.id),
      mode,
    };
  }

  if (/popular|best\s*sell|famous|signature|top/.test(lower)) {
    const picks = availableCatalog.filter((i) => i.isBestSeller).slice(0, 3);
    const list = picks.length > 0 ? picks : availableCatalog.slice(0, 3);
    return {
      text: `These are the dishes regulars reorder the most! Tap + Add below or ask me to add two of them.`,
      addedItems: [],
      removedItems: [],
      suggestedItemIds: list.map((i) => i.id),
      mode,
    };
  }

  if (/special|chef|today|new/.test(lower)) {
    const picks = availableCatalog.filter((i) => i.isTodaySpecial).slice(0, 3);
    const list = picks.length > 0 ? picks : availableCatalog.slice(0, 3);
    return {
      text: `Fresh picks from our kitchen's specials board today! Tap + Add below to drop any into your basket.`,
      addedItems: [],
      removedItems: [],
      suggestedItemIds: list.map((i) => i.id),
      mode,
    };
  }

  if (/vegetarian|veggie|meatless/.test(lower)) {
    const picks = availableCatalog.filter((i) => (i.tags || []).includes('Vegetarian') && i.category !== 'Drinks').slice(0, 3);
    return {
      text: `Here are our tastiest vegetarian dishes right now. Tap + Add below to order!`,
      addedItems: [],
      removedItems: [],
      suggestedItemIds: picks.map((i) => i.id),
      mode,
    };
  }

  if (/spicy|pedas|sambal/.test(lower)) {
    const picks = availableCatalog.filter((i) => (i.tags || []).includes('Spicy')).slice(0, 3);
    return {
      text: `Craving some heat? These spicy favourites are top-notch — you can always customize spice level too!`,
      addedItems: [],
      removedItems: [],
      suggestedItemIds: picks.map((i) => i.id),
      mode,
    };
  }

  return {
    text: `I can help Table ${tableNumber} with weather picks, specials, or quick ordering — try saying "I want something spicy and a cold drink" or "Add two of your best sellers".`,
    addedItems: [],
    removedItems: [],
    suggestedItemIds: availableCatalog.slice(0, 2).map((i) => i.id),
    mode,
  };
}

// ---------------------------------------------------------------------------
// Public Entry Point
// ---------------------------------------------------------------------------

export async function askAiWaiter({
  userMessage,
  history = [],
  tableNumber = 1,
  weather,
  menuItems = [],
  cartItems = [],
  lastSuggestedIds = [],
}) {
  const fullCatalog = getAllCatalog(menuItems);
  const availableCatalog = getAvailableCatalog(menuItems);

  if (!isGeminiConfigured()) {
    await new Promise((resolve) => setTimeout(resolve, 260));
    return runDemoFallback({
      userMessage,
      tableNumber,
      weather,
      lastSuggestedIds,
      availableCatalog,
      cartItems,
      mode: 'missing-key',
    });
  }

  try {
    return await callGemini({
      userMessage,
      history,
      tableNumber,
      weather,
      cartItems,
      fullCatalog,
    });
  } catch (err) {
    console.warn('Gemini Waiter call failed:', err);
    const mode = err?.code === 'invalid-key' ? 'invalid-key' : 'api-error';
    return runDemoFallback({
      userMessage,
      tableNumber,
      weather,
      lastSuggestedIds,
      availableCatalog,
      cartItems,
      mode,
    });
  }
}
