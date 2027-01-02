import type { components } from './schema';

type Schemas = components['schemas'];
export type Menu = Schemas['MenuBody'];
export type Dish = Schemas['DishBody'];
export type DishInput = Schemas['DishInput'];
export type Category = Schemas['CategoryBody'];
export type HalalStatus = Schemas['Halal'];
export type Outlet = Schemas['OutletBody'];
export type Settings = Schemas['SettingsBody'];
export type Weather = Schemas['WeatherBody'];
export type Mood = Schemas['MoodName'];
export type TaxClass = Schemas['Tax'];
export type PhotoFormat = Schemas['PhotoKind'];
export type Totals = Schemas['TotalsBody'];
export type Seat = Schemas['SeatBody'];
export type Phone = Schemas['GuestBody'];
export type GuestColour = Schemas['Colour'];
export type RequestKind = Schemas['RequestKind'];
export type Basket = Schemas['BasketBody'];
export type BasketLine = Schemas['BasketLineBody'];
export type Floor = Schemas['FloorBody'];
export type FloorTable = Schemas['TableBody'];
export type Zone = Schemas['ZoneBody'];
export type Party = Schemas['PartyBody'];
export type PartyDetail = Schemas['PartyDetailBody'];
export type WaitingRequest = Schemas['WaitingRequestBody'];
export type FreeState = Schemas['FreeState'];
export type Wanted = Required<Schemas['Wanted']>;
export type LineChoice = Schemas['LineChoiceBody'];
export type OptionGroup = Schemas['OptionGroupBody'];
export type OptionGroupInput = Schemas['OptionGroupInput'];
export type Choice = Schemas['ChoiceBody'];
export type ComboSlot = Schemas['ComboSlotBody'];
export type Names = Schemas['Names'];
export type Station = Schemas['StationBody'];
export type LineProblem = Schemas['LineProblem'];
export type Service = Schemas['ServiceBody'];
export type ServiceInput = Schemas['ServiceInput'];
export type Kitchen = Schemas['KitchenBody'];
export type Ticket = Schemas['TicketBody'];
export type Again = Schemas['AgainBody'];
export type Round = Schemas['RoundBody'];
export type RoundLine = Schemas['LineBody'];
export type RoundStatus = Schemas['Status'];
export type RoundEdit = Schemas['EditInput'];
export type Board = Schemas['BoardBody'];
export type AiMessage = Schemas['MessageInput'];
export type AiReply = Schemas['ReplyBody'];
export type AddedItem = Schemas['AddedItem'];
export type RemovedItem = Schemas['RemovedItem'];
export type PhotoTarget = Schemas['PhotoTarget'];
export type UnavailableDish = Schemas['UnavailableDish'];
export type Door = Schemas['DoorBody'];
export type PersonName = Schemas['PersonName'];
export type SignedIn = Schemas['SignedInBody'];
export type Role = Schemas['RoleName'];
export type Person = Schemas['PersonBody'];
export type Device = Schemas['DeviceBody'];
export type DeviceCode = Schemas['CodeBody'];
export type Printing = Schemas['PrintingBody'];
export type PrintAgent = Schemas['PrintAgentBody'];
export type PrintingHealth = Schemas['PrintingHealthBody'];
export type AuditPage = Schemas['AuditPage'];
export type AuditEntry = Schemas['AuditBody'];
export type Bill = Schemas['BillBody'];
export type BillPart = Schemas['PartBody'];
export type Payment = Schemas['PaymentBody'];
export type PayMethod = Schemas['Method'];
export type SplitKind = Schemas['Split'];
export type GuestBill = Schemas['GuestBillBody'];
export type DinerBill = Schemas['DinerBillBody'];
export type Shift = Schemas['ShiftBody'];
export type ShiftSummary = Schemas['ShiftListBody'];
export type ZReport = Schemas['ReportBody'];
export type Sales = Schemas['SalesBody'];
export type SalesReport = Schemas['SalesReportBody'];
export type ApprovalAction = Schemas['ApprovalActionName'];
type ErrorBody = Schemas['ErrorBody'];

/** The server answered, and said no. */
export class ApiProblem extends Error {
  readonly status: number;
  readonly code: string;
  readonly lines: UnavailableDish[];
  /** With `rule_violation`: which value the server didn't accept. */
  readonly field: string | undefined;
  /** With `wrong_pin`: how many more before a five-minute wait. */
  readonly triesLeft: number;
  /** With `approval_needed`: how much comes off the order. */
  readonly amountSen: number;

  constructor(status: number, body: ErrorBody) {
    const { code, message, lines, field } = body;
    super(message);
    this.name = 'ApiProblem';
    this.status = status;
    this.code = code;
    this.lines = lines ?? [];
    this.field = field ?? undefined;
    this.triesLeft = body.triesLeft ?? 0;
    this.amountSen = body.amountSen ?? 0;
  }
}

/** No answer arrived. The server may or may not have done the work. */
export class NetworkProblem extends Error {
  constructor() {
    super('No connection');
    this.name = 'NetworkProblem';
  }
}

/** Always this site's own address: the cookies only travel there. */
export const apiUrl = (path: string) => `/api${path}`;

type Options = {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  body?: unknown;
  headers?: Record<string, string>;
};

export async function request<T>(path: string, options: Options = {}): Promise<T> {
  let response: Response;
  try {
    response = await fetch(apiUrl(path), {
      method: options.method ?? 'GET',
      credentials: 'include',
      headers: {
        ...(options.body !== undefined && { 'Content-Type': 'application/json' }),
        ...options.headers,
      },
      body: options.body === undefined ? undefined : JSON.stringify(options.body),
    });
  } catch {
    throw new NetworkProblem();
  }
  if (response.status === 204) return undefined as T;
  const data = await response.json().catch(() => null);
  if (response.ok && data !== null) return data as T;
  // A gateway error page means the API itself never answered.
  if (data === null) throw new NetworkProblem();
  throw new ApiProblem(response.status, data);
}
