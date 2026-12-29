/**
 * Weather Context Service
 * Fetches live local weather via Open-Meteo (free, no API key required) using
 * browser geolocation, falling back cleanly to Kota Samarahan / Kuching weather.
 */

export const KUCHING_COORDS = {
  latitude: 1.4596,
  longitude: 110.4272,
  locationLabel: 'Kota Samarahan',
};

export const WEATHER_PRESETS = {
  hot: {
    key: 'hot',
    label: 'Hot & Sunny 33°C',
    condition: 'Hot & Sunny',
    mood: 'hot',
    tempC: 33,
    humidity: 68,
    locationLabel: 'Kota Samarahan',
    isOverride: true,
    tip: 'Refreshing iced drinks and bright, lighter dishes shine right now.',
  },
  rainy: {
    key: 'rainy',
    label: 'Rainy & Cool 24°C',
    condition: 'Rainy & Cool',
    mood: 'rainy',
    tempC: 24,
    humidity: 91,
    locationLabel: 'Kota Samarahan',
    isOverride: true,
    tip: 'Cozy up with aromatic broths, warm soups, and soothing hot tea.',
  },
  evening: {
    key: 'evening',
    label: 'Evening Breeze 27°C',
    condition: 'Evening Breeze',
    mood: 'evening',
    tempC: 27,
    humidity: 78,
    locationLabel: 'Kota Samarahan',
    isOverride: true,
    tip: 'Perfect weather for signature comfort mains, fries to share, and cheesecake.',
  },
};

function interpretWmoCode(code, tempC) {
  if ([51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 80, 81, 82, 95, 96, 99].includes(code)) {
    return { condition: 'Rainy & Cool', mood: 'rainy' };
  }
  const hour = new Date().getHours();
  if (tempC >= 30) {
    return { condition: 'Hot & Sunny', mood: 'hot' };
  }
  if (hour >= 18 || hour < 6) {
    return { condition: 'Evening Breeze', mood: 'evening' };
  }
  if (code <= 2) {
    return { condition: 'Warm & Bright', mood: 'hot' };
  }
  return { condition: 'Warm & Breezy', mood: 'evening' };
}

function getBrowserPosition(timeoutMs = 3500) {
  return new Promise((resolve, reject) => {
    if (typeof navigator === 'undefined' || !navigator.geolocation) {
      reject(new Error('Geolocation unsupported'));
      return;
    }
    navigator.geolocation.getCurrentPosition(
      (pos) =>
        resolve({
          latitude: pos.coords.latitude,
          longitude: pos.coords.longitude,
          locationLabel: 'Your Area',
        }),
      (err) => reject(err),
      { enableHighAccuracy: false, timeout: timeoutMs, maximumAge: 10 * 60 * 1000 }
    );
  });
}

export async function fetchLiveWeather() {
  let coords = KUCHING_COORDS;
  try {
    coords = await getBrowserPosition();
  } catch {
    coords = KUCHING_COORDS;
  }

  try {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 4500);
    const url = `https://api.open-meteo.com/v1/forecast?latitude=${coords.latitude}&longitude=${coords.longitude}&current=temperature_2m,relative_humidity_2m,weather_code&timezone=auto`;
    const res = await fetch(url, { signal: controller.signal });
    clearTimeout(timer);

    if (!res.ok) throw new Error('Open-Meteo unavailable');
    const data = await res.json();
    const tempC = Math.round(data?.current?.temperature_2m ?? 30);
    const humidity = Math.round(data?.current?.relative_humidity_2m ?? 76);
    const code = Number(data?.current?.weather_code ?? 2);
    const { condition, mood } = interpretWmoCode(code, tempC);

    return {
      key: 'live',
      label: `${condition} ${tempC}°C`,
      condition,
      mood,
      tempC,
      humidity,
      locationLabel: coords.locationLabel,
      isOverride: false,
      isLiveApi: true,
      tip: WEATHER_PRESETS[mood]?.tip || WEATHER_PRESETS.hot.tip,
    };
  } catch {
    // Graceful tropical Sarawak fallback based on local clock
    const hour = new Date().getHours();
    const fallbackPreset =
      hour >= 18 || hour < 7 ? WEATHER_PRESETS.evening : WEATHER_PRESETS.hot;
    return {
      ...fallbackPreset,
      key: 'live',
      isOverride: false,
      isLiveApi: false,
      locationLabel: 'Kota Samarahan (default)',
    };
  }
}
