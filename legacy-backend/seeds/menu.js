import { MENU_ITEMS } from '../data/menuItems.js'
export async function seed(knex) {
  if (await knex('menu').first()) return // never overwrite an edited menu
  await knex('menu').insert(MENU_ITEMS.map((item, position) => ({ id: item.id, position, data: JSON.stringify(item) })))
}
