import { useWeather } from '../../api/queries';
import type { Mood, Weather } from '../../api/client';

export type MenuWeather = Pick<Weather, 'condition' | 'mood' | 'tempC' | 'locationLabel'>;

/** The menu's weather switch, for trying out how picks change. */
export const PRESETS: Record<Mood, Omit<MenuWeather, 'locationLabel'>> = {
  hot: { condition: 'Hot & Sunny', mood: 'hot', tempC: 33 },
  rainy: { condition: 'Rainy & Cool', mood: 'rainy', tempC: 24 },
  evening: { condition: 'Evening Breeze', mood: 'evening', tempC: 27 },
};
export type WeatherChoice = 'live' | Mood;

export function useMenuWeather(choice: WeatherChoice) {
  const { data } = useWeather();
  const live: MenuWeather = data ?? { ...PRESETS.hot, locationLabel: '' };
  const active =
    choice === 'live' ? live : { ...PRESETS[choice], locationLabel: live.locationLabel };
  return { live, active };
}
