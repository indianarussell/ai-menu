# Functional Requirements: Kopi & Hearth POS with QR ordering

For the restaurant owner and for testers. It says what the system must do. How it is built is in [02-SDD.md](02-SDD.md).

Status: approved for building. B0 to B5 and P1 are built (1 January 2027).

**How to read a requirement.** Each has an ID, the release and build step it lands in, the rule, and one or more checks written as *Given / When / Then*. R1 is the first product; R2 and R3 follow. "B", "C", "D" and "P" are build steps.

## 1. Decisions to confirm

The original brief had rules that clashed, or left a gap. These are the answers this document uses. The owner confirmed rows 2, 3 and 9 on 30 December 2026 and row 12 on 31 December.

| # | Question | Decision |
|---|---|---|
| 1 | Two merged tables share one bill, but the brief let a bill hold only one table. The second table would look free and open a new bill when scanned. | A bill can cover several tables. Each table can still have only one open bill. |
| 2 | A round became "Completed" as soon as the bill was paid. A takeaway paid upfront would complete before it was cooked. | A round completes when it is both served and paid. |
| 3 | "Accept & Prepare" lets a waiter do something the permission table forbids, and leaves the kitchen's own start button with nothing to do. | A setting, `Kitchen uses a screen`. Off: accepting also starts cooking. On: accepting only confirms, and the kitchen starts it. |
| 4 | Many orders at once would fight over the next order number, and some would fail. | The number is taken in one database step. Forty orders at once were tested on all three databases with none lost. |
| 5 | Some build steps needed parts from later steps. | See 1.1. |
| 6 | Screenshots of today's app show 6% SST, but SST must be hidden until a registration number is entered. | Compare screenshots with a test registration number entered. Test the "no SST" screens separately. |
| 7 | Diners' order codes travel in the web address, so they can end up in server logs. | Added as problem 19. |
| 8 | "Less spicy" and "Less Spicy" both appear as chips on some dishes, and tapping one selects both. | Added as problem 20. |
| 9 | The "Halal/No Pork" button used to match every dish that didn't mention pork. | The button keeps its name. It shows only dishes staff recorded as *certified* or *Muslim-friendly*, and the screen says that other dishes should be asked about. Only *certified* dishes carry a "Halal certified" tag. Malaysian law limits how the word "halal" may be used, so confirm the wording before launch. |
| 10 | Rounding when a bill is paid partly in cash. | Only the cash payment that finishes the bill is rounded. Earlier cash payments must be a multiple of 5 sen. |
| 11 | Service charge when menu prices include tax. | It is worked out on the price without tax. |
| 12 | The permission table covers voiding a whole order after it is accepted, but not taking one dish off it. | Only cancelling a whole accepted order needs a manager. Taking a dish off doesn't, but the last dish can't be taken off, and the activity log keeps what was there before and who changed it. |
| 13 | The first owner needs an account before anyone can make accounts. | Whoever runs the server makes a code that works once, for an hour. The first device that uses it creates the owner. |
| 14 | A phone in the basket's old version would be refused each time a friend added something. | Sending names the lines the phone was showing. Lines a friend adds a moment later stay in the basket. |
| 15 | The brief has portions left and sold out as two things, and doesn't say how they meet. | At zero the dish shows as sold out. "Mark In Stock" or a new count brings it back. |
| 16 | A set could contain a dish that asks for a choice of its own, and nobody would ask the diner. | Such a dish can't be part of a set. Sets can't contain sets. |
| 17 | Only cash payments needed an open shift, so a card payment without one would be in no Z-report. | Every payment and every refund needs an open shift. |
| 18 | Rounding when friends split a bill and each pays in cash. | Each part is rounded by itself, as in example 3. |
| 19 | What happens to a bill that is taken back to change the orders. | It keeps its number and stays in the records. The next bill gets a new number. |
| 20 | A payment of an earlier shift turns out wrong before the bill is settled. That shift's report may not change. | It goes back as a refund in the shift that is open now. |
| 21 | An order changes before its slip has printed. | The kitchen gets one correct slip, not an order with its corrections. After printing, a second slip shows only what is different, with the old number beside a new one. |
| 22 | The brief lists the backup printer in P2, but P1's failure table needs it. | Built in P1. |
| 23 | How often a slip that stops part-way prints again. | Once on the same printer, then on the backup, then staff hear of it. Otherwise a broken printer would print for ever. |
| 24 | The first printer needs somewhere to print. | It becomes the kitchen's printer by itself. The owner can change that. |

### 1.1 Changes to the build order

| Step | Gap | Answer |
|---|---|---|
| B1 | Old orders import with a payment method, but payments arrive in B5 | The payments table is created in B1 and only the import writes to it. Sales reports leave those rows out. |
| B1 | Staff accounts arrive in B2 | One shared counter key opened the staff screens. B2 removed it. |
| B1 | The AI limit is per guest session, but sessions arrive in B3 | B1 gives each phone a random cookie and limits by that. B3 replaced it with the cookie a phone gets when it scans. |
| B4, P1 | Voids and kitchen tickets also print, but the print program is step P1 | In B4 the kitchen reads tickets and voids on its screen. P1 prints the same tickets. |
| B3, B4 | A table can't close until billing exists in B5 | Staff got a temporary "Close Table" button. Since B5 it shows only when nothing is owed, for guests who leave without ordering. |
| P1 | The "printing is offline" warning depends on an open shift, and shifts arrive in B5 | B5 was built before P1, so this gap never appeared. |

## 2. Scope

| Release | Contents |
|---|---|
| **R1** | Tables and QR, menu, AI Waiter, orders and kitchen, bills, tax and payments, shifts, audit log, print agent, and approved additions 1 to 9 |
| **R2** | Inventory, loyalty, reservations, and additions 10 to 16 |
| **R3** | Several branches, LHDN MyInvois, and additions 17 and 18 |

| Addition | Release, step | Requirement |
|---|---|---|
| 1 Shared table basket | R1, B3 | FR-ORD-02 |
| 2 Portion countdown | R1, B4 | FR-MENU-07 |
| 3 Busy mode | R1, B4 | FR-KDS-05 |
| 4 Estimated wait | R1, B4 | FR-KDS-06 |
| 5 Order the same again | R1, B4 | FR-ORD-11 |
| 6 Quick service requests | R1, B3 | FR-TBL-10 |
| 7 Malay and Chinese menu | R1, B1 and B4 | FR-MENU-08 |
| 8 Training mode | R1, B6 | FR-INT-07 |
| 9 Blind cash count | R1, B5 | FR-SHIFT-04 |
| 10 AI Waiter results report | R2, C1 | FR-RPT-05 (recording starts in B1: FR-AI-07) |
| 11 Timed menus and prices | R2, C1 | FR-MENU-10 |
| 12 Pay from the phone | R2, C2 | FR-BILL-15 |
| 13 Digital receipt | R2, C2 | FR-BILL-16 |
| 14 Pickup number screen | R2, C3 | FR-KDS-08 |
| 15 After-meal feedback | R2, C3 | FR-RPT-06 |
| 16 Best-seller and margin report | R2, C4 | FR-RPT-07 |
| 17 Delivery app orders | R3, D2 | FR-INT-09 |
| 18 Offline outlet server | R3, D3 | FR-INT-10 |

## 3. Permissions

✓ allowed. **PIN** needs a manager's approval. – not allowed. A manager is the Owner, or any staff member the Owner marks as an approver.

| Action | Owner | Cashier | Waiter | Kitchen | Guest |
|---|---|---|---|---|---|
| Place a round | ✓ | ✓ | ✓ | – | ✓ own session |
| Accept a round | ✓ | ✓ | ✓ | – | – |
| Accept and start together (only when `Kitchen uses a screen` is off) | ✓ | ✓ | ✓ | – | – |
| Advance to Preparing or Ready | ✓ | ✓ | – | ✓ | – |
| Mark served | ✓ | ✓ | ✓ | – | – |
| Cancel a `New` round | ✓ | ✓ | ✓ | – | – |
| Void after `Confirmed` (the whole round) | ✓ | PIN | PIN | – | – |
| Edit a round, before or after it is confirmed | ✓ | ✓ | ✓ | – | – |
| Set or clear Rush | ✓ | ✓ | ✓ | ✓ | – |
| Toggle sold out, set portions left | ✓ | ✓ | – | ✓ | – |
| Set busy mode | ✓ | ✓ | – | ✓ | – |
| Edit menu and prices | ✓ | – | – | – | – |
| Open a table, move, merge, split | ✓ | ✓ | ✓ | – | – |
| Acknowledge a service request | ✓ | ✓ | ✓ | – | – |
| Rotate a table's QR key | ✓ | – | – | – | – |
| Issue or reopen a bill | ✓ | ✓ | – | – | – |
| Take payment | ✓ | ✓ | – | – | – |
| Discount, refund, void a payment | ✓ | PIN | – | – | – |
| Open or close a shift, cash in, cash out | ✓ | ✓ | – | – | – |
| Correct a closed cash count | ✓ | PIN | – | – | – |
| Print a kitchen ticket again | ✓ | ✓ | ✓ | ✓ | – |
| Print a receipt again | ✓ | ✓ | – | – | – |
| Open the drawer without a cash payment | ✓ | PIN | – | – | – |
| Register a device | ✓ | – | – | – | – |
| Settings, staff, audit log, reports, printing | ✓ | – | – | – | – |

## 4. Requirements

### 4.1 Staff access: FR-AUTH

**FR-AUTH-01 · R1, B2 · Registered devices.** Staff screens open only on a device a manager has registered. Registration can be cancelled at any time. A new device needs a code from the owner's screen, which works once, for 10 minutes.
- Given an unregistered tablet, when it opens the counter, then it shows the registration screen and no order data.
- Given a registered tablet, when the Owner cancels it, then its next request is refused.

**FR-AUTH-02 · R1, B2 · Switch staff by PIN.** Each person has a 6-digit PIN. Switching doesn't unregister the device. The PIN is asked for again after 16 hours. A PIN such as 111111 or 123456 is refused. PINs are never shown or stored as typed.
- Given Aina is signed in, when Ben enters his PIN, then the screen shows Ben's name and only the tabs his role allows.

**FR-AUTH-03 · R1, B2 · Lockout.** Five wrong PINs in a row for one person on one device lock that pair for 5 minutes. Other people can still sign in there.
- Given four wrong tries, when the fifth is wrong, then sign-in for that person on that device is refused for 5 minutes, even with the right PIN, and the audit log records it.

**FR-AUTH-04 · R1, B2 · Permissions are checked by the server.** Hiding a button is not protection. Section 3 is the rule.
- Given a waiter's device, when it asks the server to take a payment directly, then the server refuses.
- Every row of the table in section 3 that is built has a test for every role, and the test reads the table from this document.

**FR-AUTH-05 · R1, B2 · Manager approval.** Approval covers one action, on one thing, for one amount. It works once and expires after 60 s. The log keeps who asked and who approved.
- Given approval for a RM 5.00 discount on bill A, when it is used for RM 6.00 or on bill B, then it is refused.
- Given an approval already used, when it is sent again, then it is refused.

**FR-AUTH-06 · R1, B2 · Request limits.** Limits are per guest session, with a high ceiling for the shared restaurant Wi-Fi, so one busy phone can't block the room.
- Given 200 phones on one Wi-Fi address browsing normally, then none is refused.
- Given one phone sending 100 basket changes in 10 s, then that phone is slowed and the others are not.

**FR-AUTH-07 · R1, B2 · The old shared counter key is gone.**
- Given a request with the old counter key and no staff sign-in, then the server refuses it.

### 4.2 Tables and sessions: FR-TBL

**FR-TBL-01 · R1, B3 · Zones and floor plan.** Tables belong to a zone (Indoor, Outdoor, VIP, or the owner's own) and show one status: Vacant, Occupied, Bill Requested, Reserved or Cleaning.
- Given a table with an open session, then it shows Occupied, or Bill Requested once the bill has been asked for.
- Given a session closes, then its tables show Cleaning until staff tap "Ready for Guests", or the next guests scan. The owner can turn the Cleaning step off.

**FR-TBL-02 · R1, B3 · Permanent QR key.** Each printed code holds a random key, not the table number. The Owner can replace it, which stops the old print working.
- Given a replaced key, when a phone scans the old print, then it sees "Please ask our staff for help" and joins nothing.

**FR-TBL-03 · R1, B3 · The server decides the table.** A phone joins the table's open session and gets a private cookie. The phone never names a table.
- Given a phone joined to table 4, when its request is changed to say table 9, then the order still goes to table 4.

**FR-TBL-04 · R1, B3 · Who opens a table.** Setting: *Scanning opens the table* (default) or *Staff open the table*.
- Given the default, when a vacant table is scanned, then a session opens and staff still have to accept the first round.
- Given *Staff open the table*, when a vacant table is scanned, then the diner sees "Please ask our staff to open this table".
- Given a Reserved table, when it is scanned, then the diner sees the same, whatever the setting.

**FR-TBL-05 · R1, B3 · Old links.** `/menu?table=4` shows "Please scan the QR on your table" and orders nothing.

**FR-TBL-06 · R1, B3 · The session ends the access.** When a session closes, its phones can no longer order.
- Given a diner who has paid and left, when they tap Order at home, then they see "This table has been closed. Thank you for visiting".

**FR-TBL-07 · R1, B3 · Move.** Moving a session to a vacant table keeps its orders, basket and phones.
- Given a round is being cooked, when table 4 moves to table 9, then the counter, kitchen and diners all show table 9, and phones keep working without scanning again.

**FR-TBL-08 · R1, B3 · Merge.** Two open sessions become one bill that covers both tables.
- Given tables 4 and 5 are merged, when a new phone scans table 5, then it joins the shared bill and no second bill opens.
- Given a diner at table 5 sends an order while the cashier merges, then the order appears once, on the merged bill.
- Given either table has a payment recorded, then merging is refused with the reason.

**FR-TBL-09 · R1, B3 · Split.** Staff move chosen lines into a new session at a vacant table.
- Given a bill of RM 72.10, when lines worth RM 16.50 are split out, then the two add up to RM 72.10.

**FR-TBL-10 · R1, B3 · Service requests.** Diners can ask for a waiter, water, cutlery, a baby chair, clearing, or the bill. The counter chimes and staff tap to acknowledge. The same request from one table within 2 minutes counts once.
- Given table 4 asked for water 90 s ago, when it asks again, then the counter still shows one request.

**FR-TBL-11 · R1, B3 · Takeaway and walk-in.** Staff can open a session with no table, and take an order for any session.
- Given a guest without a phone, when a waiter sends their order, then it goes to New Orders marked "Taken by Staff".

**FR-TBL-12 · R1, B3, changed in B5 · Close Table.** Tables close by themselves (FR-BILL-13). Staff close one by hand only when nothing is owed, such as when guests leave without ordering.
- Given an order that isn't served, paid or cancelled, then closing is refused with the reason.

### 4.3 Menu: FR-MENU

**FR-MENU-01 · R1, B1 · Menu data.** Dishes have a category, price, photo, description, preparation time, tags and tax class. Categories come from the owner's settings.
- Given the owner renames "Sides", then the diner's category buttons follow within 2 s.

**FR-MENU-02 · R1, B4 · Variants.** A dish may have sizes with their own prices. The card then shows "from RM x", using the lowest price in stock. The chosen size and its price are kept on the order.
- Given the chosen size sells out while it is in a basket, then the line says so and nothing is ordered.

**FR-MENU-03 · R1, B4 · Modifier groups.** A group has a minimum and maximum number of choices, free or priced. A dish with a required group opens the customise sheet; other dishes still add in one tap.
- Given "Choose your egg" is required, when the diner taps + Add, then the sheet opens and Add stays off until an egg is chosen.
- Given "Add fried egg +RM 2.00" is ticked, then the line costs RM 2.00 more on the basket, the ticket total and the bill.

**FR-MENU-04 · R1, B4 · Combos.** A combo has one price and a fixed set of slots. Each part goes to its own kitchen station. Its tax class is its own.
- Given a set with a main and a drink, when it is accepted, then the kitchen and the bar each get their part, marked with the name of the set.

**FR-MENU-05 · R1, B1 · Halal status and allergens.** Halal status is *certified*, *Muslim-friendly*, *non-halal* or *not recorded*, set by staff. New and imported dishes are *not recorded*. Allergens are typed as a list. "We have checked this dish" separates *none* from *not recorded*.
- Given a dish that is *not recorded*, then it never appears under the "Halal/No Pork" filter, whatever its description says.
- Given a dish with no allergens recorded, then the diner sees "Allergens not recorded. Please ask our staff".

**FR-MENU-06 · R1, B1 · Sold out.** Kitchen or counter can switch it. It reaches open menus within 2 s and changes nothing else about the dish.
- Given one person edits a price while another marks the dish sold out, then both changes are kept.
- Given a basket with a dish that just sold out, when the diner sends it, then nothing is ordered, the dish is named, and the basket offers to remove it.

**FR-MENU-07 · R1, B4 · Portions left.** Optional count per dish. Diners see "3 left" at 5 or fewer. It clears at the start of each business day. Parts of a set count too.
- Given 5 portions, when 20 phones order one each at the same moment, then exactly 5 succeed.
- Given a round is cancelled before cooking starts, then its portions return. After cooking starts they don't.

**FR-MENU-08 · R1, B1 and B4 · Three languages.** English, Bahasa Melayu and Simplified Chinese. Interface text comes in B1 and dish text in B4. Missing text shows in English. Kitchen tickets use one language, set by the owner. A native speaker checks the wording before launch.

**FR-MENU-09 · R1, B1 · Archive and photos.** Deleting a dish hides it; past orders keep its name and price. Photos are resized in the browser to 320 and 640 pixels wide and kept outside the database. The sample photos are all under 80 kB.
- Given a dish with past orders, when it is deleted, then those orders and their totals are unchanged and can still be edited.

**FR-MENU-10 · R2, C1 · Timed menus and prices.** Menus and prices by day and time. The price when the diner sends the order applies, and they confirm if it changed while in the basket.

### 4.4 Ordering: FR-ORD

**FR-ORD-01 · R1, B1 · Basket lines.** Lines merge only when dish, variant, modifiers and note are all the same.
- Given one Nasi Lemak "less spicy", when a plain Nasi Lemak is added, then the basket shows two lines.
- Given a refresh or a lost signal, then the basket is still there.

**FR-ORD-02 · R1, B3 · Shared basket.** One basket per table. Each line shows who added it, by colour and optional nickname. Diners change only their own lines, and may send everything or only their own. A diner who hasn't typed a name is "Guest 2".
- Given two phones, when one adds a dish, then the other shows it within 1 s.
- Given both phones tap Send at the same moment, then one round is created and the other phone sees "Already sent".

**FR-ORD-03 · R1, B1 · No duplicates.** Each attempt to send carries a code that is reused on retry.
- Given the signal drops after the server saved the order, when the phone retries, then it receives the same order and no second one exists.

**FR-ORD-04 · R1, B1 · The server sets the price.** The basket total comes from the server. Name, price, choices and tax class are copied onto the line when it is ordered.
- Given a price changes after ordering, then the order keeps its old price, including when staff edit another line.

**FR-ORD-05 · R1, B1 (Served and Completed: B5) · Round states.** `New → Confirmed → Preparing → Ready → Served → Completed`, or `Cancelled`. Anything else is refused.

| State | Set by | On the counter board | Shown to the diner |
|---|---|---|---|
| New | Diner or staff sends | New Orders | Sent |
| Confirmed | Counter accepts | Preparing | Preparing |
| Preparing | Kitchen starts, or accepting when there is no kitchen screen | Preparing | Preparing |
| Ready | All its tickets are ready | Ready / Completed | Ready |
| Served | Waiter or counter | Ready / Completed | Ready (done) |
| Completed | The system, once served **and** paid | Ready / Completed | Completed |
| Cancelled | Staff, with a reason | Cancelled | Cancelled |

- Given a takeaway paid before cooking, then its round still moves through Preparing, Ready and Served, and becomes Completed on Served.
- Given a Completed round, when anyone tries to edit or cancel it, then the server refuses.

**FR-ORD-06 · R1, B1 · Cancel and void.** Diners can't cancel. Staff cancel a `New` round with a reason. From `Confirmed`, a void needs a reason and manager approval (approval arrives in B2; until then only a reason).
- Given no reason, then the cancel button stays off and the server refuses.

**FR-ORD-07 · R1, B1 · Two people editing.** The second save is refused with "Someone else changed this order", and shows the latest version. Neither change is lost silently.

**FR-ORD-08 · R1, B1 · Order numbers.** They restart at 1 each business day and never repeat within it.

**FR-ORD-09 · R1, B1 · Quick notes.** Chips are free preferences only. The same chip never appears twice, whatever its capitals.
- Given a dish with its own "Less spicy" chip, then the general "Less Spicy" chip is not added.

**FR-ORD-10 · R1, B1 · The diner sees every round.** The tracker shows all rounds in the session and survives a refresh. B1 finds them by a private cookie on the phone; B3 loads them from the session.

**FR-ORD-11 · R1, B4 · Order again.** Copies a past round into the basket after checking price, stock and required choices, and says what changed. It never orders by itself.
- Given one dish is sold out and another costs more, when the diner taps Order again, then the rest is in the basket, the missing dish is named, and so is the one with a new price.

### 4.5 Kitchen: FR-KDS

**FR-KDS-01 · R1, B4 · One ticket per station.**
- Given a round with one drink and two mains, when it is confirmed, then the bar and the hot kitchen each get one ticket, and the round is Ready only when both are.

**FR-KDS-02 · R1, B4 · Kitchen screen.** Large text, no prices, filter by station, time since ordering, chime on a new ticket, Rush shown first. Each device remembers its station. The time turns orange after 15 minutes.

**FR-KDS-03 · R1, B4 · With or without a kitchen screen.** See decision 3.
- Given `Kitchen uses a screen` is off, when a waiter taps Accept & Prepare, then the round is Preparing.
- Given it is on, when the waiter taps Accept, then the round is Confirmed and waits for the kitchen to start it.

**FR-KDS-04 · R1, B4 · Void after confirming.** The kitchen sees the line crossed out, and a cancelled order with its reason until somebody taps "Seen". A void slip prints from P1.

**FR-KDS-05 · R1, B4 · Busy mode.** Normal, Busy (adds minutes to waits) or Paused (diners browse but can't send; their basket stays). Busy and Paused end by themselves after the chosen time. Staff can always order.

**FR-KDS-06 · R1, B4 · Estimated wait.** Shown as a range rounded to 5 minutes, such as "15 to 20 min", and labelled an estimate. It counts each dish's preparation time, what its station still has to make (four orders side by side), and busy mode.

**FR-KDS-07 · R1, B1 · Existing counter features stay.** Chime, elapsed time, orange highlight after 5 minutes unaccepted, new-order banner.

**FR-KDS-08 · R2, C3 · Pickup screen.** `/pickup` shows Preparing and Ready numbers for takeaway.

### 4.6 Bills, tax and payments: FR-BILL

**FR-BILL-01 · R1, B5 · Calculation order.** All amounts are whole sen. Round half up only where marked (R).

1. Line total = (variant price + modifiers) × quantity.
2. Take off line discounts, then spread any bill discount (R) across the lines by largest remainder.
3. Service charge (R) = rate × net subtotal. Optional; dine-in only by default.
4. Service tax (R) = rate × net subtotal, once per tax class. **Never charged on the service charge.**
5. Total = net subtotal + service charge + tax.
6. 5-sen rounding, for cash only, once, when the bill is settled.

**FR-BILL-02 · R1, B5 · Tax settings.** Rates are dated settings the owner can change; a bill uses the rate for its business date.

| Tax class | Rate now | Applies to |
|---|---|---|
| `fnb` | 6% | Food and non-alcoholic drinks |
| `alcohol_tobacco` | 8% | Alcohol and tobacco sold in the outlet |
| `none` | 0% | Items outside service tax |

**FR-BILL-03 · R1, B1 · No SST number, no SST.** Until the owner enters an SST registration number, no tax is charged and no tax line appears on any screen or receipt.

**FR-BILL-04 · R1, B5 · Worked examples.** Tests must reproduce every figure. 10% service charge; all amounts in RM.

| | Ex. 1 | Ex. 2 | Ex. 4 | Ex. 5 | Ex. 6 |
|---|---|---|---|---|---|
| What it shows | Basic bill | 10% manager discount | Two tax classes | Prices include tax | No SST number |
| Lines | 2 × 18.90, 1 × 16.50, 2 × 8.90 | Same as 1 | Beer 25.00, laksa 16.50 | 1 × 18.90 | Same as 1 |
| Discount | – | 7.21 | – | – | – |
| Net subtotal | 72.10 | 64.89 | 41.50 | 17.83 | 72.10 |
| Service charge | 7.21 | 6.49 | 4.15 | 1.78 | 7.21 |
| Tax at 6% | 4.33 | 3.89 | 0.99 | 1.07 | – |
| Tax at 8% | – | – | 2.00 | – | – |
| **Total** | **83.64** | **75.27** | **48.64** | **20.68** | **79.31** |
| Cash rounding | +0.01 | −0.02 | +0.01 | +0.02 | −0.01 |
| **Cash due** | **83.65** | **75.25** | **48.65** | **20.70** | **79.30** |

In example 2 the 7.21 discount spreads as 3.78, 1.65 and 1.78.

**Example 3, equal split.** 83.64 between 5: four pay 16.73 and one pays 16.72. If all pay cash: 4 × 16.75 + 16.70 = 83.70, and +0.06 is recorded as rounding.

**Example 7, part cash.** 83.64: 50.00 in cash first, then the rest. By card the rest is 33.64. By cash it is 33.65, with +0.01 rounding.

**FR-BILL-05 · R1, B5 · Tax included in prices.** Optional setting. Tax = price × rate ÷ (100 + rate), per tax class.

**FR-BILL-06 · R1, B5 · Rounding by payment method.** Default: cash is rounded; card, DuitNow QR and e-wallets are exact. The owner can change it per method.

**FR-BILL-07 · R1, B5 · Split a bill.** By item, by person (using who added each line) or equally. Parts always add up to the bill, to the sen; leftover sen go to the largest remainders, then the first part. Dishes that staff took down belong to nobody's phone, so they form a part of their own. One piece of three shared pieces is exactly a third.

**FR-BILL-08 · R1, B5 · Payments.** Cash with change, card, DuitNow QR, e-wallets, partial payments, deposits. Several payments can settle one bill.
- Given RM 83.65 due in cash, when the diner gives RM 100, then the change shown is RM 16.35.
- Given two cashiers settle the same bill at once, then one succeeds and the other sees "Already paid".
- Given a lost reply, when the cashier taps again, then the payment is recorded once.

**FR-BILL-09 · R1, B5 · Staff confirm e-payments.** In R1 staff check their own bank app or terminal and enter the reference. A diner's screenshot is not proof, and the screen says so.

**FR-BILL-10 · R1, B5 · Discounts, refunds, voids.** All need manager approval. A refund is a new record; the first payment never changes. Refunds can't exceed what was paid. A payment can be taken back until the bill is settled; after that, only refunded.
- Given a manager approved 10%, when the cashier sends 20%, then it is refused and asks again.

**FR-BILL-11 · R1, B5 · Asking for the bill.** Asking doesn't block another round. Issuing the bill freezes it, and is refused while an order waits to be accepted. Adding more needs staff to reopen it. A bill with a payment can't be reopened until that payment is voided.

**FR-BILL-12 · R1, B5 · The diner's bill.** Diners see their running bill, labelled "Estimate" until it is issued.

**FR-BILL-13 · R1, B5 · Settling closes the table.** When the bill is fully paid and every round is served, the session closes, in whichever order that happens.
- Given a takeaway paid upfront, when its last dish is served, then it closes.

**FR-BILL-14 · R1, P2 · Receipts.** Show the outlet's name, address and SST number (if any), bill number, business date, lines, discounts, service charge, tax by class, rounding, payments and change.

**FR-BILL-15 · R2, C2 · Pay from the phone.** Through one payment provider's hosted DuitNow QR. Marked paid only after the provider confirms to the server. Each customer needs their own provider account.

**FR-BILL-16 · R2, C2 · Digital receipt.** A private link that expires after 90 days. No phone number or email needed.

### 4.7 Shifts: FR-SHIFT

**FR-SHIFT-01 · R1, B5 · One open shift per drawer.** Opens with a counted float. Every payment and refund needs an open shift (decision 17).

**FR-SHIFT-02 · R1, B5 · Cash in and out.** Each needs a reason and appears on the Z-report.

**FR-SHIFT-03 · R1, B5 · Z-report.** Gross, discounts, net, service charge, tax by class, rounding, payments by method, refunds, voids and cash difference. Once closed it never changes.
- Given a closed shift, then payments by method minus refunds equal net + service charge + tax + rounding for that shift's settled bills, to the sen. Deposits for bills that aren't settled yet, and refunds after a sale, have lines of their own.

**FR-SHIFT-04 · R1, B5 · Blind count.** The cashier enters counted cash first. Only then do the expected amount and difference appear. The count can't be edited, only corrected by a manager with a reason, and both figures are kept.

### 4.8 AI Waiter: FR-AI

**FR-AI-01 · R1, B1 · The server writes the instructions.** The phone sends only a message, the basket, and the weather if the diner picked one. Limits apply per phone, plus a daily cap for the outlet.
- Given a request with its own instructions for the AI, then they are ignored or refused.

**FR-AI-02 · R1, B1 · Nothing from the AI is trusted.** Every suggested change is checked: the dish exists, is in stock, quantity is 1 to 20, required choices are present. Prices come from the menu.
- Given a dish with a required choice, when the AI adds it, then the diner gets a card to choose, not a line in the basket.

**FR-AI-03 · R1, B1 · It never orders.** It only changes the basket.

**FR-AI-04 · R1, B1 · Allergens and halal.** It answers only from recorded facts. If nothing is recorded it says so and offers to call staff. It never says a dish is safe for an allergy.
- Given a dish with no allergens recorded, when a diner asks "is this safe for a peanut allergy?", then the answer says it isn't recorded and offers staff.

**FR-AI-05 · R1, B1 · Weather picks follow the menu.** They use each dish's weather setting. No dish names are built into the code.

**FR-AI-06 · R1, B1 · Always answers.** After 8 s, or on any fault, the built-in rules reply instead. Diners never see technical wording.

**FR-AI-07 · R1, B1 · Record suggestions.** Shown, added and ordered, so the R2 report has history. No diner's name or message text is kept.

**FR-AI-08 · R1, B4 · Language.** Replies in the language the diner chose. A dish that needs a choice is offered as a card, never added by itself. The built-in rules answer in all three languages, but understand questions best in English.

### 4.9 Reports and audit: FR-RPT

**FR-RPT-01 · R1, B1 (from payments: B5) · Sales figures.** Worked out by the server, not from the orders on screen. Net sales and tax are separate. They count settled bills: "Net Sales Today (RM)", after discounts, without service charge and tax. Unpaid orders are not sales.

**FR-RPT-02 · R1, B2 · Audit log.** Every create, edit, void, discount, refund, price change, setting change, drawer opening and PIN failure, with who, when, before and after. Nobody can edit or delete entries.

**FR-RPT-03 · R1, B5 · Daily sales.** By business date, category, dish and payment method, for up to 100 days at a time. A bill counts on the day it is settled.

**FR-RPT-04 · R1, B6 · Export.** Reports download as CSV.

**FR-RPT-05 · R2, C1 · AI Waiter results.** Compares basket size, add-on rate and accepted suggestions with ordinary QR orders. It states that this doesn't prove the AI caused the difference.

**FR-RPT-06 · R2, C3 · Feedback.** One tap per dish after paying, always optional. Low scores alert the manager.

**FR-RPT-07 · R2, C4 · Best sellers and margin.** Dishes with no cost are listed separately, not shown as 100% margin.

### 4.10 Printing, settings and connections: FR-INT

**FR-INT-01 · R1, B1 (logo: P2) · Outlet settings.** Name, logo, address, location, receipt text, opening hours, service charge, SST number. The day-end hour is set once by `posctl outlet-init`. Used everywhere the name "Kopi & Hearth" is typed in today.

**FR-INT-02 · R1, B1 · Weather.** Fetched by the server for the outlet's location, shared for 15 minutes. The diner's phone is never asked for its location.

**FR-INT-03 · R1, P1 · Printing never blocks an order.**

| Situation | What must happen |
|---|---|
| Printer off or unreachable | Retry after 2, 5 and 15 s, then use the backup printer with "FOR: KITCHEN" on top. No backup: mark Failed and alert the counter |
| Printer has no paper, or its cover is open | Nothing is sent to it. Otherwise as above |
| Connection drops or paper runs out part-way, or the agent stops while printing | Kitchen tickets print again, marked "POSSIBLE DUPLICATE". Receipts (P2) ask staff first |
| Agent was offline and jobs piled up | Print those under 10 minutes old. List older ones for staff to choose |
| Agent silent for 90 s while a shift is open | Counter and kitchen screens show "Printing is offline. Use the kitchen screen.", or "Tell the kitchen about new orders." where the kitchen has no screen |

- Given any row of this table, when an order is accepted, then it is accepted as fast as without a printer.
- Given two agents with the same identity, when a slip waits, then exactly one prints it.

**FR-INT-04 · R1, P1 · Connect the agent.** An 8-character code from the admin screen, usable once, for 10 minutes. The Owner can cut off an agent at any time. Adding or removing a printer, and disconnecting, take a manager's PIN at the agent. A test print, a preview, and printing a kitchen ticket again don't.

**FR-INT-05 · R1, P1 and P2 · Agent screens.** Connect, Status, Printers, Jobs (P1) and Settings (P2), in plain words. A printer that can't report its state shows "Status not available", never "OK". The agent shows English, Malay or Chinese.

**FR-INT-08 · R1, P1 · Kitchen slips.** One for each station of an accepted order: table, order number, time, dishes with their choices and notes, in the kitchen's language and without prices. Also for a change (only what is different) and a cancelled order. On 80 mm and 58 mm paper.
- Given an order with English, Malay and Chinese words, when it prints, then all of them can be read, whatever fonts the printer has.
- Given a cook who taps Start or Ready, then nothing prints.

**FR-INT-09 · R1, P1 · Routing.** The Owner chooses a printer for the kitchen, for each station, and as the backup. A station without its own uses the kitchen's.

**FR-INT-10 · R1, P1 · Slips that didn't print.** Counter and kitchen list them, with "Print Again" and "Done". Any order's slips can be printed again, marked "COPY"; the activity log says who did it, or on which computer.

**FR-INT-06 · R1, P2 · Cash drawer.** Opens only for a cash payment or with approval. The command expires after 10 s, is never repeated, and every opening is logged.

**FR-INT-07 · R1, B6 · Training mode.** A separate copy with sample data, a permanent "TRAINING" banner, "TRAINING" on receipts, no real payments, and a reset button.

**FR-INT-08 · R3, D2 · MyInvois.** Brought forward for any customer whose sales are above the exemption limit.

**FR-INT-09 · R3, D2 · Delivery apps.** GrabFood, foodpanda and ShopeeFood, each after partner approval. Until then staff type these orders in with a "Delivery" tag.

**FR-INT-10 · R3, D3 · Offline outlet server.** Orders continue without internet on the restaurant's Wi-Fi, and catch up later.

### 4.11 Other R2 and R3 modules

| ID | Release | Requirement |
|---|---|---|
| FR-INV-01 | R2, C4 | Ingredients, recipes, stock counts and low-stock alerts. Selling a dish reduces its ingredients. |
| FR-LOY-01 | R2, C3 | Points by phone number, only with the diner's consent, which they can withdraw. |
| FR-RSV-01 | R2, C3 | Bookings with name, time and party size. The table shows Reserved from a chosen time before. |
| FR-ORG-01 | R3, D1 | Several branches with a shared menu, branch prices and combined reports. |

## 5. Non-functional requirements

| ID | Requirement | How it is measured |
|---|---|---|
| NFR-01 | Cached menu reads take under 10 ms and simple commands under 25 ms on the server, for 95% of requests. Excludes PIN checks, AI, uploads and reports. | Server timings on staging with function and database both in Singapore. Cold starts reported separately. B0 confirms whether these are realistic. |
| NFR-02 | Something visible happens within 100 ms of a tap. | Playwright timing on the guest menu, basket and order board |
| NFR-03 | The guest menu is usable within 2.5 s on a mid-range phone on slow 4G. | Lighthouse, simulated slow 4G, 4× slower processor |
| NFR-04 | A sent order shows at the counter within 1 s. | `scripts/staging-check.mjs`, then an end-to-end test |
| NFR-05 | Losing the network never loses a basket or duplicates an order. Staff screens say they are offline and block payments. | Playwright with the network cut before, during and after sending |
| NFR-06 | 60 tables, 200 phones and 5 rounds a second for 10 minutes, with none lost or doubled. | Load test against `crates/server` on a test machine. Never against Vercel, whose rules forbid it without permission. |
| NFR-07 | Guest JavaScript is under 128 kB gzip and contains no staff code. | `npm run budget` on every pull request |
| NFR-08 | The same build runs on PostgreSQL, MySQL 8 and SQLite. | Contract tests on all three on every pull request |
| NFR-09 | English screens match today's design except for listed changes. | Playwright comparison with the baseline screenshots. Differences are listed in 7 to 9 |
| NFR-10 | No card numbers, PINs, session codes or connection strings in logs. | Automated log scan during the end-to-end tests |
| NFR-11 | A backup restores to a working system. | Drill in B6, timed and written down |

## 6. Trace: today's problems to requirements and tests

Problems 1 to 18 are from the brief. 19 and 20 were found while reading the code.

| # | Problem | Requirement | Step | Test that proves it is gone |
|---|---|---|---|---|
| 1 | The phone chooses the table | FR-TBL-03, 05 | B3 | `api: order_ignores_table_sent_by_client`, `playwright: the table comes from the scan, never from the address` |
| 2 | Anyone can use the restaurant's AI key | FR-AI-01 | B1 | `api: the_model_only_proposes_and_the_server_prices`, `one_phone_can_not_flood_the_ai` |
| 3 | One dish can't have two different notes | FR-ORD-01 | B1 | `vitest: basket keeps lines with different notes` |
| 4 | "Complete / Paid" is one button | FR-ORD-05, FR-BILL-08 | B5 | `api: a_round_completes_when_it_is_served_and_paid_in_any_order` |
| 5 | Sales count unpaid orders and tax | FR-RPT-01 | B1, B5 | `api: sales_exclude_unpaid_and_tax` |
| 6 | Halal is guessed from words | FR-MENU-05, FR-AI-04 | B1 | `vitest: only recorded dishes match the halal filter`, `domain: never_claims_halal_or_safe` |
| 7 | Any status can become any other | FR-ORD-05 | B1 | `domain: round_transition_table` (every pair) |
| 8 | Editing re-prices the whole order | FR-ORD-04 | B1 | `api: edit_keeps_original_prices_even_after_the_dish_is_deleted` |
| 9 | Paid add-ons are never charged | FR-MENU-03 | B1, B4 | B1: `live: a chip that promises a price` is refused. B4: `domain: modifier_price_reaches_total`, `api: an_option_costs_the_same_in_the_basket_the_order_and_the_total` |
| 10 | Photos live inside menu rows | FR-MENU-09 | B1 | `api: photos_go_to_storage_and_never_into_the_menu` |
| 11 | Sample photos total 4.9 MB | FR-MENU-09 | B1 | All six samples are 80 kB or less, in two sizes |
| 12 | A retry creates a second order | FR-ORD-03 | B1 | `api: same_key_returns_same_order` |
| 13 | Two people overwrite each other | FR-ORD-07, FR-MENU-06 | B1 | `api: second_edit_is_conflict`, `sold_out_keeps_price_edit_and_the_other_way_round` |
| 14 | Refresh loses basket and tracker | FR-ORD-01, 10 | B1, B3 | `playwright: refresh keeps the basket and the orders` |
| 15 | Money is floating point, tax is fixed | FR-BILL-01, 02 | B1, B5 | `domain`: worked examples 1 to 7, to the sen |
| 16 | The menu asks for the phone's location | FR-INT-02 | B1 | `playwright: the menu never asks where the diner is` |
| 17 | Diners see staff links and technical words | FR-AI-06 | B1 | `playwright: diners see no way into the staff screens`, and the bundle budget |
| 18 | Two reset buttons do nothing | removed | B1 | Baseline comparison lists them as removed |
| 19 | Order codes travel in the web address | FR-TBL-03, NFR-10 | B1 with a private cookie, B3 with the session | `api: phones_see_only_their_own_table` |
| 20 | The same chip appears twice | FR-ORD-09 | B1 | `vitest: chips ignore capitals` |

## 7. What looks different after B1

Compared with the original pictures, using the same photos and a test SST number. Everything not listed here is the same.

| Screen | Change | Why |
|---|---|---|
| Menu, weather button | "Table QR Links" and "Counter Dashboard" gone; language choice added | Problem 17, FR-MENU-08 |
| Menu, Halal/No Pork | Shows only recorded dishes, with a line that says so | Problem 6 |
| Customise sheet | No repeated chip; allergen line; "Add as a separate item" when the dish is already in the basket | Problems 3 and 20, FR-MENU-05 |
| Basket | SST appears only with an SST number; service charge row when set; sold-out dishes named, with one button to remove them | FR-BILL-03, FR-MENU-06 |
| AI Waiter | "Demo Mode" and the model's name gone | Problem 17 |
| Order board | "Reset Demo" replaced by "Settings"; "Total Sales" is now "Order Value Today", before tax; "Complete / Paid" is now "Mark Served", and "Paid" is "Served"; cancelled orders show the reason | Problems 4, 5 and 18, FR-ORD-06 |
| Menu manager | "Reset Default" gone | Problem 18 |
| Food editor | Halal status, SST type and allergens added; the remark example no longer suggests an unpaid extra | Problems 6 and 9 |
| New | Outlet settings; a question asking why an order is cancelled; a message with "Try Again" when the menu can't load | FR-INT-01, FR-ORD-06 |

## 8. What looks different after B2

The diner's screens are the same to the pixel.

| Screen | Change | Why |
|---|---|---|
| Order board | A button with the name of the person signed in. On a phone it adds a line to the top bar | FR-AUTH-02 |
| Order board | Buttons a person may not use are hidden: Settings, Menu Manager, and the steps, ✕ and Edit on a ticket | FR-AUTH-04, section 3 |
| Outlet settings | Three tabs at the top: Settings, Staff & Devices, Activity Log | FR-AUTH-01, FR-RPT-02 |
| Gone | The browser's question for the counter key | FR-AUTH-07 |
| New | Set up a device; choose your name and enter your PIN; manager approval; Staff & Devices; Activity Log | FR-AUTH-01, 02, 05 |

## 9. What looks different after B3

| Screen | Change | Why |
|---|---|---|
| Menu, weather button | "Ask Our Staff" at the top, with six buttons | FR-TBL-10 |
| Basket | Once a second phone joins: a coloured name on each line, your own name with a pencil, and "Send only mine". With one phone it looks as before | FR-ORD-02 |
| Order board | A third tab, "Tables". A bar when a table asks for something. "Open Menu (T4)" is gone, because opening a menu now takes a seat at a table | FR-TBL-01, 10 |
| Table QR pop-up | The outlet's own tables; Print This One, Print All and New Code. "Open Tab" is gone, for the same reason | FR-TBL-02 |
| Staff pop-ups | A ✕ in the corner | They could only be closed by tapping beside them |
| Approval | It no longer appears for taking a dish off | Decision 12 |
| Outlet settings | A fourth tab, "Tables", and two switches: who opens a table, and the cleaning step | FR-TBL-01, 04 |
| New | Three messages for a phone without a table; the floor plan; a table's page with take order, move, merge, split and close; QR cards to print; setting up zones and tables | FR-TBL |

## 10. What looks different after B4

The menu, basket and pop-ups look as before for a dish without sizes, options or a count.

| Screen | Change | Why |
|---|---|---|
| Menu card, Best Sellers strip | "from RM x" when sizes differ in price; "3 left" from five down | FR-MENU-02, 07 |
| Customise sheet | Sizes, options and the parts of a set above the quick preferences. The button names what is still to choose | FR-MENU-03, 04 |
| Basket | The choices under each dish; the estimated wait, or why the order can't be sent, above the button | FR-KDS-05, 06 |
| Order status | The remaining wait, and "Order again" once the food is ready | FR-KDS-06, FR-ORD-11 |
| Menu in Malay or Chinese | Dishes, options and categories too, where the owner has translated them | FR-MENU-08 |
| Order board | A pill with the kitchen's pace (Normal, Busy, Paused). "Kitchen Screen" when it is switched on. A lightning button for Rush beside ✕, and a Rush mark. Choices under each dish. On a phone the top bar is one line taller | FR-KDS-02, 05 |
| Edit an order, take an order | Choices for each dish, with "Change choices" | FR-MENU-03 |
| Menu Manager | An "Options" button, and a # button for the portions | FR-MENU-03, 07 |
| Food editor | Three cards at the end: sizes, options and station; set meal; Malay and Chinese | FR-MENU-02 to 04, 08 |
| Outlet settings | "Kitchen", "Stations", and two boxes for translations under each category | FR-KDS-01, 03 |
| New | The kitchen screen at `/kitchen` | FR-KDS-02 |

## 11. What looks different after B5

The menu, basket and order status are the same to the pixel.

| Screen | Change | Why |
|---|---|---|
| Menu, weather button | "View Bill" under "Ask Our Staff" | FR-BILL-12 |
| Order board | Two more tabs, "Bills" and "Shift", for the owner and cashiers. On a phone the tabs can be swiped. "Order Value Today" is now "Net Sales Today". An order that is on a bill says so and can't be changed | FR-BILL, FR-SHIFT, FR-RPT-01 |
| Tickets and bills of a takeaway | The name alone, without "Table" in front | It isn't a table |
| A table's page | "Make Bill" or "Open Bill" comes first. "Close Table" shows only when nothing is owed | FR-BILL-11, FR-TBL-12 |
| Floor plan | The amount is what is still to pay, and "Paid" when nothing is | FR-BILL-13 |
| Outlet settings | "Bills": prices that include SST, service charge on takeaway, and which payments round to 5 sen. A fifth tab, "Reports" | FR-BILL-02, 05, 06, FR-RPT-03 |
| New | The bill with split, discount, payment and refund; the shift with the blind count and the Z-report; the sales report; the diner's bill | FR-BILL, FR-SHIFT, FR-RPT-03 |

## 12. What looks different after P1

Without a printer, every screen for diners, the counter and the kitchen is the same to the pixel.

| Screen | Change | Why |
|---|---|---|
| The owner's pages | A sixth tab, "Printing" | FR-INT-04, 09 |
| Order board and kitchen screen | A red box at the top, only when a printer is in trouble or a slip didn't print | FR-INT-03, 10 |
| A ticket on the order board | A small printer button, only where a printer is set up | FR-INT-10 |
| New | The Printing page; the print program with Connect, Status, Printers and Jobs | FR-INT-04, 05 |
