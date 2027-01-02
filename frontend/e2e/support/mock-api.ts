import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, type Page, type Route } from '@playwright/test';
import type {
  AiReply,
  AuditPage,
  Basket,
  BasketLine,
  Bill,
  Board,
  Device,
  Door,
  Floor,
  GuestBill,
  Kitchen,
  Menu,
  Outlet,
  PartyDetail,
  Payment,
  PayMethod,
  Person,
  Role,
  Round,
  RoundStatus,
  SalesReport,
  Seat,
  Settings,
  Shift,
  ShiftSummary,
  Ticket,
  Totals,
  Weather,
  Printing,
  PrintingHealth,
} from '../../src/api/client';
import { describe, NOTHING_WANTED, priceOf } from '../../src/shared/choices';
import menuFile from './menu.json' with { type: 'json' };
import deepFile from './menu-b4.json' with { type: 'json' };

/** Screens show times and "x minutes ago", so the clock has to stand still. */
export const NOW = new Date('2026-12-30T12:30:00+08:00');

const PLAIN_DISH = {
  ...{ nameIn: {}, descriptionIn: {}, sizes: [], optionGroupIds: [], combo: [] },
  ...{ stationId: null, portionsLeft: null },
};
/** A menu of plain dishes, as the first pictures were taken with. */
export const MENU = {
  ...menuFile,
  optionGroups: [],
  stations: [],
  dishes: menuFile.dishes.map((dish) => ({ ...PLAIN_DISH, ...dish })),
} as unknown as Menu;
/** What the server answers after `posctl seed-demo`, with readable IDs: sizes, options, a set and a bar. */
export const DEEP_MENU = deepFile as Menu;

export const OUTLET: Outlet = {
  name: 'Kopi & Hearth',
  address: '',
  openingHours: '',
  serviceChargeBp: 0,
  taxes: [{ class: 'fnb', rateBp: 600 }],
  pricesIncludeTax: false,
  kitchenUsesScreen: false,
  service: { mode: 'normal', extraMinutes: 0, until: null },
};

export const SETTINGS: Settings = {
  name: 'Kopi & Hearth',
  address: '12 Jalan Contoh, 94300 Kota Samarahan',
  openingHours: '8 am to 10 pm',
  receiptNote: 'Terima kasih!',
  locationLabel: 'Kota Samarahan',
  latitude: 1.4596,
  longitude: 110.4272,
  sstNumber: 'W10-1808-32000001',
  foodTaxBp: 600,
  alcoholTaxBp: 800,
  serviceChargeBp: 0,
  serviceChargeOnTakeaway: false,
  pricesIncludeTax: false,
  roundedMethods: ['cash'],
  kitchenUsesScreen: false,
  staffOpenTables: false,
  cleaningStep: true,
  kitchenLanguage: 'en',
  version: 1,
};

const WEATHER: Weather = {
  condition: 'Hot & Sunny',
  mood: 'hot',
  tempC: 31,
  humidity: 74,
  locationLabel: 'Kota Samarahan',
  isLive: true,
};

type RoundInput = {
  number: number;
  table: number;
  status: RoundStatus;
  minutesAgo: number;
  lines: { dish: string; quantity: number; note?: string; swappedFrom?: string }[];
  extra?: Partial<Round>;
};

export function round(input: RoundInput): Round {
  const id = `round-${input.number}`;
  const lines = input.lines.map((line, i) => {
    const dish = MENU.dishes.find((other) => other.name === line.dish);
    if (!dish) throw new Error(`No dish called ${line.dish} in menu.json`);
    return {
      id: `${id}-${i}`,
      dishId: dish.id,
      name: dish.name,
      unitPriceSen: dish.priceSen,
      quantity: line.quantity,
      note: line.note ?? '',
      choices: [],
      lineTotalSen: dish.priceSen * line.quantity,
      swappedFrom: line.swappedFrom ?? null,
    };
  });
  const netSen = lines.reduce((sum, line) => sum + line.lineTotalSen, 0);
  const amountSen = Math.round(netSen * 0.06);
  const at = new Date(NOW.getTime() - input.minutesAgo * 60_000).toISOString();
  return {
    id,
    orderNumber: input.number,
    tableLabel: String(input.table),
    isTakeaway: false,
    status: input.status,
    source: 'qr',
    lines,
    totals: {
      netSen,
      serviceChargeSen: 0,
      taxes: [{ class: 'fnb', rateBp: 600, amountSen }],
      totalSen: netSen + amountSen,
    },
    counterNote: '',
    isRush: false,
    expectedAt: null,
    createdAt: at,
    updatedAt: at,
    version: 1,
    ...input.extra,
  };
}

export const COUNTER_EDIT: Partial<Round> = {
  counterNote: 'Out of tiger prawns today',
  lastEdit: { at: NOW.toISOString(), summary: 'Swapped 1 dish' },
};

const ROUNDS: Round[] = [
  round({
    number: 108,
    table: 4,
    status: 'new',
    minutesAgo: 0,
    lines: [
      { dish: 'Nasi Lemak Ayam Berempah', quantity: 2, note: 'Less spicy' },
      { dish: 'Heritage Sarawak Laksa', quantity: 1 },
    ],
  }),
  round({
    number: 107,
    table: 7,
    status: 'new',
    minutesAgo: 8,
    extra: { source: 'ai_waiter' },
    lines: [{ dish: 'Smoked Duck Aglio Olio', quantity: 1 }],
  }),
  round({
    number: 106,
    table: 2,
    status: 'preparing',
    minutesAgo: 12,
    extra: COUNTER_EDIT,
    lines: [
      { dish: 'Salted Egg Buttermilk Chicken', quantity: 1, swappedFrom: 'Heritage Sarawak Laksa' },
    ],
  }),
  round({
    number: 105,
    table: 1,
    status: 'ready',
    minutesAgo: 20,
    lines: [{ dish: 'Roasted Chicken & Pesto Melt', quantity: 2 }],
  }),
  round({
    number: 104,
    table: 5,
    status: 'served',
    minutesAgo: 75,
    lines: [{ dish: 'Nasi Lemak Ayam Berempah', quantity: 1 }],
  }),
  round({
    number: 103,
    table: 3,
    status: 'cancelled',
    minutesAgo: 90,
    extra: { voidReason: 'Wrong table' },
    lines: [{ dish: 'Heritage Sarawak Laksa', quantity: 1 }],
  }),
];

/** Figures as the server counts them. Sales come from paid bills, not from orders. */
export function boardOf(rounds: Round[]): Board {
  const count = (...states: RoundStatus[]) =>
    rounds.filter((other) => states.includes(other.status)).length;
  return {
    businessDate: '2026-12-30',
    figures: {
      active: count('new', 'confirmed', 'preparing', 'ready'),
      waiting: count('new'),
      served: count('served', 'completed'),
      netSalesSen: 48_230,
    },
    rounds,
  };
}
export const BOARD = boardOf(ROUNDS);

const font = (path: string) =>
  readFileSync(
    fileURLToPath(new URL(`../../node_modules/@fontsource-variable/${path}`, import.meta.url)),
  );
const FRAUNCES = font('fraunces/files/fraunces-latin-opsz-normal.woff2');
const JAKARTA = font('plus-jakarta-sans/files/plus-jakarta-sans-latin-wght-normal.woff2');
const FONT_CSS = `
@font-face { font-family: 'Fraunces'; font-weight: 100 900; src: url(https://fonts.gstatic.com/fraunces.woff2) format('woff2'); }
@font-face { font-family: 'Plus Jakarta Sans'; font-weight: 200 800; src: url(https://fonts.gstatic.com/jakarta.woff2) format('woff2'); }
`;

const ago = (minutes: number) => new Date(NOW.getTime() - minutes * 60_000).toISOString();

/** A phone at table 4, on its own. */
export const SEAT: Seat = {
  tableLabel: '4',
  status: 'open',
  myGuestId: 'me',
  guests: [{ id: 'me', number: 1, nickname: '', colour: 'terracotta' }],
  requests: [],
};

/** The same table with a friend, who has a name and has added a drink. */
export const SHARED_SEAT: Seat = {
  ...SEAT,
  guests: [...SEAT.guests, { id: 'mei', number: 2, nickname: 'Mei', colour: 'sage' }],
};
const LEMAK = 'Nasi Lemak Ayam Berempah';
export function basketLine(dish: string, more: Partial<BasketLine> = {}): BasketLine {
  const found = MENU.dishes.find((other) => other.name === dish);
  if (!found) throw new Error(`No dish called ${dish} in menu.json`);
  return {
    id: `line-${found.id}`,
    dishId: found.id,
    name: found.name,
    unitPriceSen: found.priceSen,
    quantity: 1,
    note: '',
    guestId: 'me',
    isMine: true,
    problem: null,
    wanted: NOTHING_WANTED,
    choices: [],
    fromAi: false,
    ...more,
  };
}

const tableIn = (zoneId: string) => (number: number) => ({
  id: `table-${number}`,
  label: String(number),
  zoneId,
  state: number === 3 ? ('reserved' as const) : number === 9 ? ('cleaning' as const) : ('vacant' as const),
  qrKey: `qrkeyoftable${String(number).padStart(2, '0')}`,
  version: 1,
});
/** Twelve tables, as `posctl seed-demo` makes them, in the middle of lunch. */
export const FLOOR: Floor = {
  zones: [
    { id: 'indoor', name: 'Indoor', version: 1 },
    { id: 'outdoor', name: 'Outdoor', version: 1 },
  ],
  tables: [
    ...[1, 2, 3, 4, 5, 6, 7, 8].map(tableIn('indoor')),
    ...[9, 10, 11, 12].map(tableIn('outdoor')),
  ],
  parties: [
    {
      id: 'party-4',
      label: '4',
      tableIds: ['table-4'],
      status: 'open',
      guests: 3,
      orders: 1,
      openOrders: 1,
      openedAt: ago(35),
      totalSen: 5756,
      dueSen: 5756,
      hasPaid: false,
    },
    {
      id: 'party-5',
      label: '5 + 6',
      tableIds: ['table-5', 'table-6'],
      status: 'open',
      guests: 1,
      orders: 1,
      openOrders: 0,
      openedAt: ago(80),
      totalSen: 2003,
      dueSen: 2003,
      hasPaid: false,
    },
    {
      id: 'party-7',
      label: '7',
      tableIds: ['table-7'],
      status: 'bill_requested',
      guests: 2,
      orders: 1,
      openOrders: 0,
      openedAt: ago(62),
      totalSen: 2109,
      dueSen: 2109,
      hasPaid: false,
    },
    {
      id: 'party-t',
      label: 'Encik Lim',
      tableIds: [],
      status: 'open',
      guests: 0,
      orders: 1,
      openOrders: 1,
      openedAt: ago(6),
      totalSen: 1749,
      dueSen: 1749,
      hasPaid: false,
    },
  ],
  requests: [],
};
export const REQUESTS: Floor['requests'] = [
  { id: 'wish-1', partyId: 'party-7', tableLabel: '7', kind: 'bill', askedAt: ago(1) },
  { id: 'wish-2', partyId: 'party-4', tableLabel: '4', kind: 'water', askedAt: ago(0) },
];

const PARTY_ROUNDS = [
  round({
    number: 108,
    table: 4,
    status: 'new',
    minutesAgo: 0,
    lines: [
      { dish: 'Nasi Lemak Ayam Berempah', quantity: 2, note: 'Less spicy' },
      { dish: 'Heritage Sarawak Laksa', quantity: 1 },
    ],
  }),
];
export const PARTY: PartyDetail = {
  id: 'party-4',
  label: '4',
  status: 'open',
  rounds: PARTY_ROUNDS,
  totals: PARTY_ROUNDS[0]!.totals,
  dueSen: PARTY_ROUNDS[0]!.totals.totalSen,
  hasPaid: false,
};

const CASHIER = 'ben';
/** RM 54.30 of food, 10% service charge and 6% SST: RM 62.99, or RM 63.00 in cash. */
export const BILL: Bill = {
  id: 'bill-41',
  sessionId: 'party-7',
  number: 41,
  label: '7',
  isTakeaway: false,
  status: 'issued',
  lines: [
    {
      id: 'bill-line-1',
      orderNumber: 107,
      name: 'Nasi Lemak Ayam Berempah',
      choices: [{ kind: 'option', id: 'option-fried-egg', name: 'Fried egg', priceSen: 200 }],
      quantity: 2,
      unitPriceSen: 1890,
      grossSen: 3780,
      discount: null,
      discountSen: 0,
    },
    {
      id: 'bill-line-2',
      orderNumber: 109,
      name: 'Heritage Sarawak Laksa',
      choices: [],
      quantity: 1,
      unitPriceSen: 1650,
      grossSen: 1650,
      discount: null,
      discountSen: 0,
    },
  ],
  discount: null,
  grossSen: 5430,
  discountSen: 0,
  totals: {
    netSen: 5430,
    serviceChargeSen: 543,
    taxes: [{ class: 'fnb', rateBp: 600, amountSen: 326 }],
    totalSen: 6299,
  },
  pricesIncludeTax: false,
  split: 'whole',
  parts: [
    { name: '', guestNumber: null, picks: [], amountSen: 6299, dueSen: 6299, roundedDueSen: 6300 },
  ],
  roundingSen: 0,
  dueSen: 6299,
  roundedMethods: ['cash'],
  payments: [],
  refunds: [],
  issuedAt: ago(4),
  settledAt: null,
  version: 1,
};
const paidWith = (more: Partial<Payment>): Payment => ({
  id: 'payment-1',
  part: 0,
  method: 'cash',
  amountSen: 6300,
  roundingSen: 1,
  tenderedSen: 10_000,
  changeSen: 3700,
  reference: '',
  takenById: CASHIER,
  createdAt: ago(1),
  voidReason: null,
  refundableSen: 6300,
  ...more,
});
export const PAID_BILL: Bill = {
  ...BILL,
  status: 'settled',
  parts: [{ ...BILL.parts[0]!, dueSen: 0, roundedDueSen: 0 }],
  dueSen: 0,
  roundingSen: 1,
  payments: [paidWith({})],
  settledAt: ago(1),
  version: 2,
};
/** Mei has paid her part by DuitNow QR. Two others still have to. */
export const SPLIT_BILL: Bill = {
  ...BILL,
  split: 'by_guest',
  parts: [
    { name: 'Mei', guestNumber: 1, picks: [], amountSen: 2192, dueSen: 0, roundedDueSen: 0 },
    { name: '', guestNumber: 2, picks: [], amountSen: 2193, dueSen: 2193, roundedDueSen: 2195 },
    { name: '', guestNumber: null, picks: [], amountSen: 1914, dueSen: 1914, roundedDueSen: 1915 },
  ],
  dueSen: 4107,
  payments: [
    paidWith({
      ...{ id: 'payment-2', method: 'duitnow_qr', reference: 'MBB 8812 4471' },
      ...{ amountSen: 2192, roundingSen: 0, tenderedSen: null, changeSen: 0, refundableSen: 2192 },
    }),
  ],
  version: 4,
};
const paidBill = (number: number, label: string, minutes: number, method: PayMethod, sen: number): Bill => ({
  ...PAID_BILL,
  ...{ id: `bill-${number}`, number, label, settledAt: ago(minutes) },
  totals: { ...BILL.totals, totalSen: sen },
  roundingSen: 0,
  payments: [paidWith({ id: `payment-${number}`, method, amountSen: sen })],
});
const BILLS: Bill[] = [
  BILL,
  { ...SPLIT_BILL, id: 'bill-40', number: 40, label: '2', issuedAt: ago(9) },
  paidBill(39, '1', 18, 'cash', 4215),
  paidBill(38, '11', 33, 'card', 12_840),
  { ...paidBill(37, 'Encik Lim', 51, 'duitnow_qr', 1890), isTakeaway: true },
];

export const SHIFT: Shift = {
  id: 'shift-1',
  status: 'open',
  floatSen: 20_000,
  openedById: CASHIER,
  openedAt: ago(270),
  closedAt: null,
  payments: 23,
  moves: [
    { kind: 'out', amountSen: 1200, reason: 'Ice', byId: CASHIER, at: ago(95) },
    { kind: 'in', amountSen: 5000, reason: 'Change from the bank', byId: 'aina', at: ago(40) },
  ],
  count: null,
  corrections: [],
};
/** Cash: 200.00 + 284.35 - 10.00 + 50.00 - 12.00 is 512.35, and 50 sen are missing. */
export const COUNTED_SHIFT: Shift = {
  ...SHIFT,
  status: 'counted',
  count: {
    countedSen: 51_185,
    differenceSen: -50,
    byId: CASHIER,
    at: ago(0),
    report: {
      sales: {
        bills: 21,
        grossSen: 49_480,
        discountSen: 1250,
        netSen: 48_230,
        serviceChargeSen: 4823,
        taxes: [{ class: 'fnb', rateBp: 600, amountSen: 2894 }],
        totalSen: 55_947,
        roundingSen: 3,
      },
      methods: [
        { method: 'cash', count: 12, takenSen: 28_435, refundedSen: 1000 },
        { method: 'card', count: 5, takenSen: 17_940, refundedSen: 0 },
        { method: 'duitnow_qr', count: 4, takenSen: 7685, refundedSen: 0 },
        { method: 'e_wallet', count: 1, takenSen: 1890, refundedSen: 0 },
      ],
      refunds: { count: 1, amountSen: 1000 },
      voidedPayments: { count: 1, amountSen: 2100 },
      voidedOrders: { count: 2, amountSen: 3540 },
      heldSen: 0,
      heldBeforeSen: 0,
      floatSen: 20_000,
      cashInSen: 5000,
      cashOutSen: 1200,
      expectedCashSen: 51_235,
    },
  },
};
const SHIFTS: ShiftSummary[] = [
  { ...SHIFT, netSen: null },
  ...[1, 2, 3].map((days) => ({
    id: `shift-${days + 1}`,
    status: 'closed' as const,
    openedById: days === 2 ? 'aina' : CASHIER,
    openedAt: ago(days * 1440 + 260),
    closedAt: ago(days * 1440 - 420),
    netSen: 96_120 - days * 7340,
  })),
];
const REPORT: SalesReport = {
  sales: COUNTED_SHIFT.count!.report.sales,
  days: [{ day: '2026-12-30', sales: COUNTED_SHIFT.count!.report.sales }],
  categories: [
    { name: 'Mains', quantity: 19, netSen: 33_120 },
    { name: 'Light Meals', quantity: 7, netSen: 9410 },
    { name: 'Drinks', quantity: 6, netSen: 5700 },
  ],
  dishes: [
    { name: 'Nasi Lemak Ayam Berempah', quantity: 11, netSen: 20_040 },
    { name: 'Heritage Sarawak Laksa', quantity: 8, netSen: 13_080 },
    { name: 'Roasted Chicken & Pesto Melt', quantity: 7, netSen: 9410 },
    { name: 'Gula Melaka Pandan Latte', quantity: 6, netSen: 5700 },
  ],
  methods: COUNTED_SHIFT.count!.report.methods,
  refunds: COUNTED_SHIFT.count!.report.refunds,
};

/** What the phones at table 7 see of the same bill. */
export const GUEST_BILL: GuestBill = {
  bills: [
    {
      number: BILL.number,
      status: 'issued',
      lines: BILL.lines,
      ...{ grossSen: 5430, discountSen: 0, totals: BILL.totals, pricesIncludeTax: false },
      ...{ split: SPLIT_BILL.split, parts: SPLIT_BILL.parts, roundingSen: 0, dueSen: 4107 },
    },
  ],
  estimate: null,
};

const ticket = (number: number, minutes: number, more: Partial<Ticket>): Ticket => ({
  id: `ticket-${number}-${more.stationId ?? 'kitchen'}`,
  roundId: `round-${number}`,
  orderNumber: number,
  tableLabel: '4',
  stationId: null,
  status: 'waiting',
  isRush: false,
  lines: [],
  counterNote: '',
  lastEdit: null,
  voidReason: null,
  orderedAt: ago(minutes),
  createdAt: ago(minutes),
  startedAt: null,
  ...more,
});
const made = (name: string, quantity: number, more: Partial<Ticket['lines'][number]> = {}) => ({
  ...{ name, quantity, details: [], note: '', isChanged: false, isStruck: false },
  ...more,
});
/** A kitchen and a bar in the middle of lunch. */
export const KITCHEN: Kitchen = {
  stations: DEEP_MENU.stations,
  tickets: [
    ticket(111, 6, {
      tableLabel: '2',
      isRush: true,
      status: 'cooking',
      lines: [made('Heritage Sarawak Laksa', 2, { note: 'Extra lime' })],
    }),
    ticket(109, 18, {
      lines: [
        made('Nasi Lemak Ayam Berempah', 1, { details: ['Fried egg', 'Hearth Lunch Set'] }),
        made('Truffle Parmesan Fries', 2, { isStruck: true }),
        made('Salted Egg Buttermilk Chicken', 1, { isChanged: true, note: 'No chilli' }),
      ],
      counterNote: 'Customer agreed to swap',
    }),
    ticket(109, 18, {
      stationId: 'station-bar',
      lines: [made('Gula Melaka Pandan Latte', 2, { details: ['Large', 'Iced'] })],
    }),
    ticket(110, 9, {
      tableLabel: 'Encik Lim',
      status: 'cancelled',
      voidReason: 'Customer changed their mind',
      lines: [made('Smoked Duck Aglio Olio', 1)],
    }),
  ],
};

const FLOOR_WORK = ['manage_tables', 'answer_requests', 'place_round'];
const PACE = ['set_rush', 'reprint_ticket', 'set_busy_mode'];
const TILL = ['issue_bill', 'take_payment', 'manage_shift'];

/** What each role may do, as the server lists it. The server has the real test. */
const MAY: Record<Role, string[]> = {
  owner: [
    'accept_round',
    'advance_round',
    'serve_round',
    'cancel_new_round',
    'void_confirmed',
    'edit_round',
    'set_availability',
    'edit_menu',
    'manage_outlet',
    'register_device',
    'rotate_table_key',
    'give_money_back',
    'correct_cash_count',
    ...FLOOR_WORK,
    ...PACE,
    ...TILL,
  ],
  cashier: [
    'accept_round',
    'advance_round',
    'serve_round',
    'cancel_new_round',
    'edit_round',
    'set_availability',
    ...FLOOR_WORK,
    ...PACE,
    ...TILL,
  ],
  waiter: [
    ...['accept_round', 'serve_round', 'cancel_new_round', 'edit_round', 'set_rush', 'reprint_ticket'],
    ...FLOOR_WORK,
  ],
  kitchen: ['advance_round', 'set_availability', ...PACE],
};

const PEOPLE: Person[] = [
  { id: 'aina', name: 'Aina', role: 'owner', isApprover: false, isArchived: false, version: 1 },
  { id: 'ben', name: 'Ben', role: 'cashier', isApprover: false, isArchived: false, version: 1 },
  { id: 'siti', name: 'Siti', role: 'waiter', isApprover: true, isArchived: false, version: 1 },
  { id: 'raj', name: 'Raj', role: 'kitchen', isApprover: false, isArchived: false, version: 1 },
];

/** The staff entrance, with one of the four people signed in, or nobody. */
export function doorFor(role: Role | null): Door {
  const person = PEOPLE.find((other) => other.role === role);
  const isManager = (other: Person) => other.role === 'owner' || other.isApprover;
  return {
    deviceName: 'Counter tablet',
    needsOwner: false,
    people: PEOPLE.map((other) => ({
      id: other.id,
      name: other.name,
      isManager: isManager(other),
    })),
    signedIn: person
      ? {
          id: person.id,
          name: person.name,
          role: person.role,
          isManager: isManager(person),
          may: MAY[person.role],
          mayWithApproval: 
            person.role === 'cashier'
              ? ['void_confirmed', 'give_money_back', 'correct_cash_count']
              : [],
        }
      : null,
  };
}

const DEVICES: Device[] = [
  {
    id: 'd1',
    name: 'Counter tablet',
    signedInStaffId: 'aina',
    isThisOne: true,
    lastUsedAt: '2026-12-30T04:20:00Z',
    createdAt: '2026-12-01T01:00:00Z',
  },
  {
    id: 'd2',
    name: 'Kitchen screen',
    signedInStaffId: null,
    isThisOne: false,
    lastUsedAt: '2026-12-29T13:05:00Z',
    createdAt: '2026-12-01T01:10:00Z',
  },
];

const entry = (id: number, minutes: number, action: string, target: string, more: object = {}) => ({
  id: `log-${id}`,
  at: new Date(NOW.getTime() - minutes * 60_000).toISOString(),
  staffId: 'ben',
  approverId: null,
  deviceId: 'd1',
  action,
  target,
  before: {},
  after: {},
  ...more,
});
const LOG: AuditPage = {
  date: '2026-12-30',
  hasMore: false,
  entries: [
    entry(5, 4, 'round.voided', '#103 · 3', {
      approverId: 'aina',
      after: { reason: 'Wrong table', voided_sen: '1650' },
    }),
    entry(4, 5, 'pin.failed', 'Siti', { staffId: null }),
    entry(3, 20, 'round.edited', '#106 · 2', {
      before: { net_sen: '1650' },
      after: {
        net_sen: '1990',
        changes: 'Swapped Heritage Sarawak Laksa → Salted Egg Buttermilk Chicken',
      },
    }),
    entry(2, 65, 'dish.edited', 'Nasi Lemak Ayam Berempah', {
      staffId: 'aina',
      before: { price_sen: '1790', halal_status: 'unspecified' },
      after: { price_sen: '1890', halal_status: 'certified' },
    }),
    entry(1, 70, 'staff.signed_in', 'Counter tablet', { staffId: 'aina' }),
  ],
};

/** A restaurant without printers, as in every step before P1. */
export const NO_PRINTING: PrintingHealth = {
  isOn: false,
  isOffline: false,
  stuck: [],
  problems: [],
};
const KITCHEN_PRINTER: Printing['printers'][number] = {
  id: 'printer-1',
  agentId: 'agent-1',
  name: 'Kitchen printer',
  paperDots: 576,
  status: 'ready',
};
export const PRINTERS: Printing = {
  agents: [
    {
      id: 'agent-1',
      name: 'Counter computer',
      program: '1.0.0',
      needsUpdate: false,
      lastSeenAt: ago(0),
    },
    {
      id: 'agent-2',
      name: 'Office laptop',
      program: '1.0.0',
      needsUpdate: false,
      lastSeenAt: ago(45),
    },
  ],
  printers: [
    KITCHEN_PRINTER,
    { ...KITCHEN_PRINTER, id: 'printer-2', name: 'Bar printer', paperDots: 384, status: 'paper_out' },
    { ...KITCHEN_PRINTER, id: 'printer-3', name: 'Counter printer', status: 'unknown' },
  ],
  routes: [
    { purpose: 'kitchen', stationName: '', printerId: 'printer-1' },
    { purpose: 'station-bar', stationName: 'Bar', printerId: 'printer-2' },
    { purpose: 'station-dessert', stationName: 'Desserts', printerId: null },
    { purpose: 'backup', stationName: '', printerId: 'printer-3' },
  ],
};
export const PRINT_TROUBLE: PrintingHealth = {
  isOn: true,
  isOffline: false,
  stuck: [{ ...KITCHEN_PRINTER, status: 'paper_out' }],
  problems: [
    { id: 'job-1', orderNumber: 1041, tableLabel: '7', isTakeaway: false, kind: 'order', isLate: false, createdAt: ago(3) },
    { id: 'job-2', orderNumber: 1038, tableLabel: '2', isTakeaway: false, kind: 'void', isLate: true, createdAt: ago(14) },
  ],
};

type MockOptions = {
  /** Who is signed in on the staff screens. The owner when left out. */
  door?: Door;
  menu?: Menu;
  outlet?: Outlet;
  board?: Board;
  /** What the server answers when the diner sends their basket. */
  placed?: Round;
  /** Orders this phone already has. */
  mine?: Round[];
  aiReply?: AiReply;
  /** Where this phone sits. `null` for a phone that never scanned a code. */
  seat?: Seat | null;
  /** What is in the table's basket already. */
  basket?: BasketLine[];
  floor?: Floor;
  kitchen?: Kitchen;
  /** The estimate for the basket. */
  wait?: Basket['wait'];
  bills?: Bill[];
  shift?: Shift | null;
  printing?: PrintingHealth;
  printers?: Printing;
  /** What the diner's phone sees. */
  guestBill?: GuestBill;
  /** Answers first. Return false to use the usual answer. */
  override?: (route: Route, path: string, method: string) => Promise<boolean> | boolean;
};

/** Answers every request the page makes, so no test touches a network. */
export async function mockApi(page: Page, options: MockOptions = {}) {
  await page.clock.setFixedTime(NOW);
  await page.addInitScript(() => {
    // Anything still moving when the picture is taken would shift it by a pixel.
    document.addEventListener('DOMContentLoaded', () => {
      const style = document.createElement('style');
      style.textContent =
        '*, *::before, *::after { animation-duration: 0s !important; animation-delay: 0s !important; scroll-behavior: auto !important; }';
      document.head.append(style);
    });
  });

  await page.route('https://fonts.googleapis.com/**', (route) =>
    route.fulfill({ contentType: 'text/css', body: FONT_CSS }),
  );
  await page.route('https://fonts.gstatic.com/**', (route) =>
    route.fulfill({
      contentType: 'font/woff2',
      headers: { 'access-control-allow-origin': '*' },
      body: route.request().url().includes('fraunces') ? FRAUNCES : JAKARTA,
    }),
  );

  let mine = options.mine ?? [];
  /** The table as the server has it. A test may change it, as another phone would. */
  const table = {
    seat: options.seat === undefined ? SEAT : options.seat,
    lines: options.basket ?? [],
    soldOut: new Set<string>(),
  };
  const basket = (): Basket => {
    const lines = table.lines.map((line) => ({
      ...line,
      problem: line.problem ?? (table.soldOut.has(line.dishId) ? ('sold_out' as const) : null),
    }));
    const outlet = options.outlet ?? OUTLET;
    return {
      lines,
      totals: totalsOf(lines, outlet),
      myTotals: totalsOf(lines.filter((line) => line.isMine), outlet),
      wait: options.wait ?? null,
    };
  };
  await page.route('**/api/**', async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace('/api', '');
    const method = request.method();
    if (await options.override?.(route, path, method)) return;
    const lineId = /^\/guest\/basket\/lines\/([\w-]+)$/.exec(path)?.[1];
    if (lineId) {
      const others = table.lines.filter((line) => line.id !== lineId);
      if (method === 'DELETE') table.lines = others;
      else {
        const { dishId, quantity, note, fromAi, wanted } = request.postDataJSON();
        const menu = options.menu ?? MENU;
        const dish = menu.dishes.find((other) => other.id === dishId)!;
        const line = {
          ...basketLine(LEMAK, { id: lineId, quantity, note, fromAi, wanted }),
          ...{ dishId, name: dish.name, unitPriceSen: priceOf(dish, wanted, menu) },
          choices: describe(dish, wanted, menu),
        };
        const at = table.lines.findIndex((other) => other.id === lineId);
        table.lines = at < 0 ? [...others, line] : table.lines.with(at, line);
      }
      return route.fulfill({ json: basket() });
    }
    if (path.startsWith('/sessions/') && method === 'GET') {
      return route.fulfill({ json: { ...PARTY, id: path.split('/')[2] } });
    }
    const billId = /^\/bills\/([\w-]+)$/.exec(path)?.[1];
    if (billId && method === 'GET') {
      const bills = options.bills ?? BILLS;
      return route.fulfill({ json: bills.find((bill) => bill.id === billId) });
    }
    if (/^\/shifts\/shift-\d$/.test(path)) {
      return route.fulfill({ json: { ...COUNTED_SHIFT, status: 'closed', closedAt: ago(0) } });
    }
    switch (`${method} ${path}`) {
      case 'GET /bills':
        return route.fulfill({ json: options.bills ?? BILLS });
      case 'GET /shifts':
        return route.fulfill({ json: SHIFTS });
      case 'GET /shifts/current':
        return route.fulfill({ json: { shift: options.shift === undefined ? SHIFT : options.shift } });
      case 'GET /admin/reports/sales':
        return route.fulfill({ json: REPORT });
      case 'GET /guest/bill':
        return route.fulfill({ json: options.guestBill ?? GUEST_BILL });
      case 'GET /menu':
        return route.fulfill({ json: options.menu ?? MENU });
      case 'GET /outlet':
        return route.fulfill({ json: options.outlet ?? OUTLET });
      case 'GET /weather':
        return route.fulfill({ json: WEATHER });
      case 'GET /events':
        return route.fulfill({
          contentType: 'text/event-stream',
          body: 'event: hello\ndata: {}\n\n',
        });
      case 'GET /guest/rounds':
        return route.fulfill({ json: mine });
      case 'POST /guest/rounds':
        mine = options.placed ? [options.placed] : [];
        table.lines = table.lines.filter(
          (line) => !request.postDataJSON().lineIds.includes(line.id),
        );
        return route.fulfill({ status: 201, json: options.placed });
      case 'GET /guest/session':
        return route.fulfill(
          table.seat
            ? { json: table.seat }
            : { status: 401, json: { code: 'no_guest', message: '' } },
        );
      case 'GET /guest/basket':
        return route.fulfill({ json: basket() });
      case 'DELETE /guest/basket/sold-out':
        table.lines = basket().lines.filter((line) => !line.problem);
        return route.fulfill({ json: basket() });
      case 'POST /guest/ai/messages':
        return route.fulfill({ json: options.aiReply });
      case 'GET /rounds':
        return route.fulfill({ json: options.board ?? BOARD });
      case 'GET /kitchen/tickets':
        return route.fulfill({ json: options.kitchen ?? KITCHEN });
      case 'GET /tables':
        return route.fulfill({ json: options.floor ?? FLOOR });
      case 'GET /printing':
        return route.fulfill({ json: options.printing ?? NO_PRINTING });
      case 'GET /admin/printing':
        return route.fulfill({ json: options.printers ?? PRINTERS });
      case 'GET /staff/door':
        return route.fulfill({ json: options.door ?? doorFor('owner') });
      case 'GET /admin/staff':
        return route.fulfill({ json: PEOPLE });
      case 'GET /admin/devices':
        return route.fulfill({ json: DEVICES });
      case 'GET /admin/audit':
        return route.fulfill({ json: LOG });
      case 'GET /admin/settings':
        return route.fulfill({ json: SETTINGS });
      default:
        throw new Error(`The page called ${method} ${path}, which has no mock`);
    }
  });
  return table;
}

function totalsOf(lines: BasketLine[], outlet: Outlet): Totals {
  const netSen = lines
    .filter((line) => !line.problem)
    .reduce((sum, line) => sum + line.quantity * line.unitPriceSen, 0);
  const serviceChargeSen = Math.round((netSen * outlet.serviceChargeBp) / 10_000);
  const taxes = outlet.taxes
    .filter((tax) => tax.class === 'fnb')
    .map((tax) => ({ ...tax, amountSen: Math.round((netSen * tax.rateBp) / 10_000) }));
  const totalSen = netSen + serviceChargeSen + taxes.reduce((sum, tax) => sum + tax.amountSen, 0);
  return { netSen, serviceChargeSen, taxes, totalSen };
}

/** Waits for fonts and pictures, so a screenshot never catches them half loaded. */
export async function settled(page: Page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all(
      [...document.images].map((img) => {
        img.loading = 'eager';
        return img.decode().catch(() => undefined);
      }),
    );
  });
}

/**
 * Compares the page with its baseline picture. It goes back to the top first,
 * because a click can scroll the page behind a pop-up by a varying amount.
 */
export async function shoot(page: Page, name: string, fullPage = false) {
  await settled(page);
  await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }));
  // Chinese letters come from the computer's own fonts, so they are covered.
  await expect(page).toHaveScreenshot(`${name}.png`, {
    fullPage,
    mask: [page.locator('button[lang=zh]')],
    maskColor: '#ffffff',
  });
}
