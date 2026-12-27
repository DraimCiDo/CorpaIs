// Прогноз и поиск городов: Open-Meteo, без ключа и регистрации.
import { current } from "./settings";
import { useStore } from "./store";
import { createStore } from "./store";
import { useEffect, useState } from "react";

export type City = { name: string; region: string; lat: number; lon: number };
export type Places = { cities: City[]; current: number };

export const placesStore = createStore<Places>("weather", { cities: [], current: 0 });

export type Kind = "clear" | "partly" | "cloudy" | "fog" | "drizzle" | "rain" | "snow" | "storm";

/** Коды погоды ВМО. */
export function describe(code: number): { kind: Kind; title: string } {
  if (code === 0) return { kind: "clear", title: "Ясно" };
  if (code <= 2) return { kind: "partly", title: "Переменная облачность" };
  if (code === 3) return { kind: "cloudy", title: "Пасмурно" };
  if (code === 45 || code === 48) return { kind: "fog", title: "Туман" };
  if (code >= 51 && code <= 57) return { kind: "drizzle", title: "Морось" };
  if ((code >= 61 && code <= 67) || (code >= 80 && code <= 82)) return { kind: "rain", title: "Дождь" };
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return { kind: "snow", title: "Снег" };
  if (code >= 95) return { kind: "storm", title: "Гроза" };
  return { kind: "cloudy", title: "Облачно" };
}

export type Hour = { time: string; temperature: number; code: number; precipitation: number; day: boolean };
export type Day = { date: string; code: number; min: number; max: number; precipitation: number; uv: number; sunrise: string; sunset: string };

export type Forecast = {
  now: {
    time: string;
    temperature: number;
    feels: number;
    code: number;
    day: boolean;
    humidity: number;
    dewPoint: number;
    pressure: number;
    /** На сколько давление изменится за три часа, мм рт. ст. */
    pressureChange: number;
    wind: number;
    direction: number;
    uv: number;
  };
  /** С текущего часа на сутки вперёд. */
  hours: Hour[];
  days: Day[];
};

type Raw = {
  current: Record<string, number> & { time: string };
  hourly: Record<string, number[]> & { time: string[] };
  daily: Record<string, number[]> & { time: string[]; sunrise: string[]; sunset: string[] };
};

const MMHG = 0.750062;

export function parseForecast({ current: c, hourly: h, daily: d }: Raw): Forecast {
  const from = Math.max(0, h.time.findIndex((t) => t.slice(0, 13) === c.time.slice(0, 13)));
  return {
    now: {
      time: c.time,
      temperature: c.temperature_2m,
      feels: c.apparent_temperature,
      code: c.weather_code,
      day: c.is_day === 1,
      humidity: c.relative_humidity_2m,
      dewPoint: c.dew_point_2m,
      // Гектопаскали в миллиметры ртутного столба.
      pressure: c.surface_pressure * MMHG,
      pressureChange: ((h.surface_pressure?.[from + 3] ?? c.surface_pressure) - c.surface_pressure) * MMHG,
      wind: c.wind_speed_10m,
      direction: c.wind_direction_10m,
      uv: h.uv_index[from],
    },
    hours: h.time.slice(from, from + 24).map((time, i) => ({
      time,
      temperature: h.temperature_2m[from + i],
      code: h.weather_code[from + i],
      precipitation: h.precipitation[from + i],
      day: h.is_day ? h.is_day[from + i] === 1 : true,
    })),
    days: d.time.map((date, i) => ({
      date,
      code: d.weather_code[i],
      min: d.temperature_2m_min[i],
      max: d.temperature_2m_max[i],
      precipitation: d.precipitation_sum[i],
      uv: d.uv_index_max[i],
      sunrise: d.sunrise[i],
      sunset: d.sunset[i],
    })),
  };
}

/** `fahrenheit` — перевести из градусов Цельсия. */
export const temperature = (value: number, fahrenheit = current().units === "f") => {
  const rounded = Math.round(fahrenheit ? (value * 9) / 5 + 32 : value);
  return `${rounded < 0 ? "−" : ""}${Math.abs(rounded)}°`;
};

const COMPASS = ["Северный", "Северо-восточный", "Восточный", "Юго-восточный", "Южный", "Юго-западный", "Западный", "Северо-западный"];
export const windName = (degrees: number) => COMPASS[Math.round(degrees / 45) % 8];

/** «Дождь» или «Снег», если сейчас сухо, а в ближайший час начнётся. */
export function precipitationSoon(forecast: Forecast): "Дождь" | "Снег" | null {
  const [now, next] = forecast.hours;
  if (!next || now.precipitation >= 0.1 || next.precipitation < 0.1) return null;
  return describe(next.code).kind === "snow" ? "Снег" : "Дождь";
}

const isWet = (h: Hour) => h.precipitation >= 0.1;
const wetName = (code: number) => (describe(code).kind === "snow" ? "Снег" : "Дождь");

/** Одной фразой: когда кончатся или начнутся осадки и каких ждать холодов ночью. */
export function summary({ hours, now }: Forecast): string {
  const parts: string[] = [];
  const at = (h: Hour) => `${Number(h.time.slice(11, 13))}:00`;
  if (hours[0] && isWet(hours[0])) {
    const dry = hours.find((h, i) => i > 0 && !isWet(h));
    const name = wetName(hours[0].code);
    parts.push(dry ? `${name} закончится к ${at(dry)}` : `${name} не закончится и через сутки`);
  } else {
    const wet = hours.find((h, i) => i > 0 && isWet(h));
    parts.push(wet ? `${wetName(wet.code)} начнётся около ${at(wet)}` : "Сутки без осадков");
  }
  // Ближайшая ночь, а если она уже идёт — её остаток.
  const start = hours.findIndex((h) => !h.day);
  if (start >= 0) {
    const rest = hours.slice(start);
    const end = rest.findIndex((h) => h.day);
    const coldest = Math.min(...(end < 0 ? rest : rest.slice(0, end)).map((h) => h.temperature));
    if (now.day || coldest < now.temperature - 0.5) parts.push(`ночью до ${temperature(coldest)}`);
  }
  return parts.join(", ");
}

export async function fetchForecast({ lat, lon }: City): Promise<Forecast> {
  const query = new URLSearchParams({
    latitude: String(lat),
    longitude: String(lon),
    current: "temperature_2m,apparent_temperature,weather_code,is_day,relative_humidity_2m,dew_point_2m,surface_pressure,wind_speed_10m,wind_direction_10m",
    hourly: "temperature_2m,weather_code,precipitation,uv_index,is_day,surface_pressure",
    daily: "weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,uv_index_max,sunrise,sunset",
    wind_speed_unit: "ms",
    timezone: "auto",
    forecast_days: "7",
  });
  const response = await fetch(`https://api.open-meteo.com/v1/forecast?${query}`);
  if (!response.ok) throw new Error("Прогноз сейчас недоступен");
  return parseForecast(await response.json());
}

export async function searchCities(name: string): Promise<City[]> {
  const query = new URLSearchParams({ name, count: "5", language: "ru" });
  const response = await fetch(`https://geocoding-api.open-meteo.com/v1/search?${query}`);
  if (!response.ok) throw new Error("Поиск городов сейчас недоступен");
  const data: { results?: { name: string; admin1?: string; country?: string; latitude: number; longitude: number }[] } =
    await response.json();
  return (data.results ?? []).map((r) => ({
    name: r.name,
    region: [r.admin1, r.country].filter(Boolean).join(", "),
    lat: r.latitude,
    lon: r.longitude,
  }));
}

/** Прогноз выбранного города; обновляется раз в 15 минут. */
export function useForecast() {
  const { cities, current } = useStore(placesStore);
  const city = cities[current] ?? cities[0];
  const [forecast, setForecast] = useState<Forecast | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    setForecast(null);
    setError("");
  }, [city?.lat, city?.lon]);

  useEffect(() => {
    if (!city) return;
    let stale = false;
    const load = () =>
      fetchForecast(city).then(
        (next) => !stale && (setForecast(next), setError("")),
        () => !stale && setError("Не удалось получить прогноз"),
      );
    void load();
    const timer = setInterval(load, 15 * 60_000);
    return () => {
      stale = true;
      clearInterval(timer);
    };
  }, [city?.lat, city?.lon, attempt]);

  return { city, forecast, error, refresh: () => setAttempt((n) => n + 1) };
}
