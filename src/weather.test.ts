import { describe as group, expect, it, vi } from "vitest";

vi.mock("./bridge", () => ({ call: () => Promise.resolve(null), subscribe: () => () => {} }));

const { describe, parseForecast, precipitationSoon, summary, temperature, windName } = await import("./weather");

const raw = {
  current: {
    time: "2026-11-27T13:15", temperature_2m: -0.4, apparent_temperature: -5, weather_code: 3, is_day: 1,
    relative_humidity_2m: 88, dew_point_2m: -2, surface_pressure: 1000, wind_speed_10m: 6, wind_direction_10m: 350,
  },
  hourly: {
    time: ["2026-11-27T12:00", "2026-11-27T13:00", "2026-11-27T14:00"],
    temperature_2m: [0, -1, -1], weather_code: [3, 3, 71], precipitation: [0, 0, 0.4], uv_index: [1, 2, 3],
  },
  daily: {
    time: ["2026-11-27"], weather_code: [71], temperature_2m_max: [0], temperature_2m_min: [-3],
    precipitation_sum: [2], uv_index_max: [1], sunrise: ["2026-11-27T08:20"], sunset: ["2026-11-27T16:10"],
  },
} as never;

group("погода", () => {
  it("начинает часы с текущего", () => {
    const forecast = parseForecast(raw);
    expect(forecast.hours[0].time).toBe("2026-11-27T13:00");
    expect(forecast.now.uv).toBe(2);
    expect(Math.round(forecast.now.pressure)).toBe(750);
  });
  it("предупреждает о снеге заранее", () => {
    expect(precipitationSoon(parseForecast(raw))).toBe("Снег");
  });
  it("говорит, когда кончатся осадки и какой будет ночь", () => {
    const hour = (h: number, precipitation: number, temperature: number, day: boolean) =>
      ({ time: `2026-11-27T${String(h).padStart(2, "0")}:00`, code: precipitation ? 71 : 3, precipitation, temperature, day });
    const now = { ...parseForecast(raw).now, temperature: -3, day: true };
    const hours = [hour(14, 0.3, -3, true), hour(15, 0.2, -3, true), hour(16, 0, -4, false), hour(17, 0, -5, false)];
    expect(summary({ now, hours, days: [] })).toBe("Снег закончится к 16:00, ночью до −5°");
    expect(summary({ now, hours: hours.slice(2).reverse(), days: [] })).toBe("Сутки без осадков, ночью до −5°");
    expect(summary({ now, hours: [hours[3], hours[0]], days: [] })).toMatch(/^Снег начнётся около 14:00/);
  });
  it("подписывает значения", () => {
    expect(temperature(-0.4)).toBe("0°");
    expect(temperature(-5.6)).toBe("−6°");
    expect(windName(350)).toBe("Северный");
    expect(describe(95).kind).toBe("storm");
  });
});
