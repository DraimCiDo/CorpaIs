import { describe, expect, it } from "vitest";
import { calculate, convertUnits, currencyRequest, exchange } from "./calc";

describe("калькулятор", () => {
  it("соблюдает порядок действий", () => {
    expect(calculate("2+2*2")).toBe(6);
    expect(calculate("(2+2)*2")).toBe(8);
    expect(calculate("2^3^2")).toBe(512);
    expect(calculate("-3 + 1,5")).toBe(-1.5);
  });
  it("понимает проценты", () => {
    expect(calculate("200+15%")).toBe(230);
    expect(calculate("200-10%")).toBe(180);
    expect(calculate("200*10%")).toBe(20);
  });
  it("не принимает не примеры", () => {
    for (const input of ["42", "-5", "2+", "(1", "1/0", "abc", "2+alert(1)", "qr 1+1"]) {
      expect(calculate(input), input).toBeNull();
    }
  });
});

describe("перевод величин", () => {
  it("длина, масса и температура", () => {
    expect(convertUnits("10 км в милях")!.value).toBeCloseTo(6.2137, 4);
    expect(convertUnits("1 кг в граммы")!.value).toBe(1000);
    expect(convertUnits("100 c в f")!.value).toBe(212);
  });
  it("разные величины не переводятся", () => {
    expect(convertUnits("10 км в кг")).toBeNull();
  });
  it("валюты по курсу к рублю", () => {
    const request = currencyRequest("100 долларов в рублях")!;
    expect(request).toEqual({ amount: 100, from: "USD", to: "RUB" });
    expect(exchange(request, { USD: 80 })).toBe(8000);
    expect(exchange({ amount: 90, from: "EUR", to: "USD" }, { EUR: 90, USD: 81 })).toBe(100);
    expect(exchange(request, {})).toBeNull();
  });
});
