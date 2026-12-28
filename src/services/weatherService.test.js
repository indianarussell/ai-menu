import { afterEach, describe, expect, it, vi } from 'vitest';
import { fetchLiveWeather } from './weatherService.js';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('fetchLiveWeather', () => {
  it('maps an Open-Meteo response to a weather preset shape', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => ({
        ok: true,
        json: async () => ({
          current: { temperature_2m: 29.4, relative_humidity_2m: 80.2, weather_code: 61 },
        }),
      }))
    );
    const weather = await fetchLiveWeather();
    expect(weather).toMatchObject({
      key: 'live',
      condition: 'Rainy & Cool',
      mood: 'rainy',
      tempC: 29,
      humidity: 80,
      isLiveApi: true,
      isOverride: false,
    });
  });

  it('falls back to a local preset when the API fails', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new Error('network down');
      })
    );
    const weather = await fetchLiveWeather();
    expect(weather.isLiveApi).toBe(false);
    expect(weather.key).toBe('live');
    expect(weather.locationLabel).toContain('Kota Samarahan');
    expect(['hot', 'evening']).toContain(weather.mood);
  });
});
