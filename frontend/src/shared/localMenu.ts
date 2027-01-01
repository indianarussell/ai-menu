import type { LineChoice, Menu } from '../api/client';
import type { Language } from '../i18n';

type Named = { name: string; nameIn?: { ms?: string; zh?: string } };

/** The menu in the diner's language. A missing translation shows in English. */
export function localMenu(menu: Menu, language: Language): Menu {
  if (language === 'en') return menu;
  const local = <T extends Named>(item: T): T => ({
    ...item,
    name: item.nameIn?.[language] || item.name,
  });
  return {
    ...menu,
    categories: menu.categories.map(local),
    optionGroups: menu.optionGroups.map((group) => ({
      ...local(group),
      choices: group.choices.map(local),
    })),
    dishes: menu.dishes.map((dish) => ({
      ...local(dish),
      description: dish.descriptionIn[language] || dish.description,
      sizes: dish.sizes.map(local),
      combo: dish.combo.map(local),
      // So that a search for the English name still finds it.
      aliases: dish.nameIn[language] ? [...dish.aliases, dish.name] : dish.aliases,
    })),
  };
}

/** Puts the menu's own words on lines, which the server names in English. */
export function lineNames(menu: Menu | undefined) {
  const names = new Map<string, string>();
  for (const { id, name, sizes } of menu?.dishes ?? []) {
    names.set(id, name);
    for (const size of sizes) names.set(size.id, size.name);
  }
  for (const { choices } of menu?.optionGroups ?? []) {
    for (const choice of choices) names.set(choice.id, choice.name);
  }
  return <T extends { dishId: string; name: string; choices: LineChoice[] }>(line: T): T => ({
    ...line,
    name: names.get(line.dishId) ?? line.name,
    choices: line.choices.map((choice) => ({ ...choice, name: names.get(choice.id) ?? choice.name })),
  });
}
