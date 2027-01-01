import { language } from "./i18n";
// Калькулятор и перевод величин для командной строки. Без eval.

/** Считает выражение. `null`, если это не пример. */
export function calculate(input: string): number | null {
  const source = input.replace(/\s+/g, "").replace(/,/g, ".").replace(/×/g, "*").replace(/÷/g, "/");
  // Одно число без действия примером не считается.
  if (!/\d/.test(source) || !/[-+*/^%(]/.test(source.slice(1)) || !/^[\d.+\-*/^%()]+$/.test(source)) {
    return null;
  }
  let at = 0;
  const peek = () => source[at];
  const eat = (char: string) => (peek() === char ? (at++, true) : false);

  /** Значение и признак «это процент»: 200+15% означает прибавить 15 процентов. */
  type Value = [number, boolean];

  function sum(): number {
    let [left] = product();
    while (peek() === "+" || peek() === "-") {
      const sign = source[at++] === "+" ? 1 : -1;
      const [right, percent] = product();
      left += sign * (percent ? left * right : right);
    }
    return left;
  }

  function product(): Value {
    let [left, percent] = power();
    while (peek() === "*" || peek() === "/") {
      const multiply = source[at++] === "*";
      const [right] = power();
      left = multiply ? left * right : left / right;
      percent = false;
    }
    return [left, percent];
  }

  function power(): Value {
    const [base, percent] = unary();
    if (!eat("^")) return [base, percent];
    return [base ** power()[0], false];
  }

  function unary(): Value {
    if (eat("-")) {
      const [value, percent] = unary();
      return [-value, percent];
    }
    if (eat("+")) return unary();
    let value: number;
    if (eat("(")) {
      value = sum();
      if (!eat(")")) throw new Error("скобка");
    } else {
      const number = /^(\d+(\.\d*)?|\.\d+)/.exec(source.slice(at));
      if (!number) throw new Error("число");
      at += number[0].length;
      value = Number(number[0]);
    }
    return eat("%") ? [value / 100, true] : [value, false];
  }

  try {
    const result = sum();
    return at === source.length && Number.isFinite(result) ? result : null;
  } catch {
    return null;
  }
}

export const formatNumber = (value: number) =>
  new Intl.NumberFormat(language(), { maximumFractionDigits: Math.abs(value) < 1 ? 6 : 4 }).format(value);

type Unit = { group: string; factor: number; name: string; names: RegExp };

const unit = (group: string, factor: number, name: string, names: string): Unit => ({
  group,
  factor,
  name,
  names: new RegExp(`^(?:${names})$`, "iu"),
});

const UNITS: Unit[] = [
  unit("length", 1000, "км", "км|километр\\p{L}*|km"),
  unit("length", 1, "м", "м|метр\\p{L}*|m"),
  unit("length", 0.01, "см", "см|сантиметр\\p{L}*|cm"),
  unit("length", 0.001, "мм", "мм|миллиметр\\p{L}*|mm"),
  unit("length", 1609.344, "миль", "мил\\p{L}*|mi|miles?"),
  unit("length", 0.3048, "фут", "фут\\p{L}*|ft|feet|foot"),
  unit("length", 0.0254, "дюйм", "дюйм\\p{L}*|in|inch\\p{L}*"),
  unit("mass", 1, "кг", "кг|килограмм\\p{L}*|kg"),
  unit("mass", 0.001, "г", "г|гр|грамм\\p{L}*|g"),
  unit("mass", 1000, "т", "т|тонн\\p{L}*|t"),
  unit("mass", 0.45359237, "фунт", "фунт\\p{L}*|lb|lbs"),
  unit("mass", 0.028349523, "унц", "унц\\p{L}*|oz"),
  unit("volume", 1, "л", "л|литр\\p{L}*|l"),
  unit("volume", 0.001, "мл", "мл|ml"),
  unit("volume", 3.785411784, "галл", "галлон\\p{L}*|gal"),
  unit("data", 1, "МБ", "мб|mb"),
  unit("data", 1024, "ГБ", "гб|gb"),
  unit("data", 1024 * 1024, "ТБ", "тб|tb"),
  unit("data", 1 / 1024, "КБ", "кб|kb"),
  unit("temperature", 0, "°C", "°?c|с|цельси\\p{L}*"),
  unit("temperature", 0, "°F", "°?f|фаренгейт\\p{L}*"),
];

const CURRENCIES: [string, RegExp][] = [
  ["RUB", /^(rub|руб\p{L}*|₽|р)$/iu],
  ["USD", /^(usd|доллар\p{L}*|бакс\p{L}*|\$)$/iu],
  ["EUR", /^(eur|евро|€)$/iu],
  ["GBP", /^(gbp|фунт\p{L}* стерлинг\p{L}*|£)$/iu],
  ["CNY", /^(cny|юан\p{L}*)$/iu],
  ["KZT", /^(kzt|тенге)$/iu],
  ["BYN", /^(byn|белорус\p{L}* руб\p{L}*)$/iu],
  ["UAH", /^(uah|гривн\p{L}*)$/iu],
  ["TRY", /^(try|лир\p{L}*)$/iu],
  ["JPY", /^(jpy|иен\p{L}*|йен\p{L}*|¥)$/iu],
];

export type Conversion = { amount: number; from: string; to: string };

/** «10 км в милях», «100 usd to rub». */
function split(input: string): [number, string, string] | null {
  const match = /^\s*(-?\d+(?:[.,]\d+)?)\s*(.+?)\s+(?:в|во|to|in)\s+(.+?)\s*$/i.exec(input);
  return match && [Number(match[1].replace(",", ".")), match[2], match[3]];
}

const findUnit = (name: string) => UNITS.find((u) => u.names.test(name));
const findCurrency = (name: string) => CURRENCIES.find(([, pattern]) => pattern.test(name))?.[0];

export function convertUnits(input: string): { value: number; unit: string } | null {
  const parts = split(input);
  if (!parts) return null;
  const [amount, fromName, toName] = parts;
  const from = findUnit(fromName);
  const to = findUnit(toName);
  if (!from || !to || from.group !== to.group) return null;
  if (from.group === "temperature") {
    if (from === to) return { value: amount, unit: to.name };
    const value = from.name === "°C" ? (amount * 9) / 5 + 32 : ((amount - 32) * 5) / 9;
    return { value, unit: to.name };
  }
  return { value: (amount * from.factor) / to.factor, unit: to.name };
}

export function currencyRequest(input: string): Conversion | null {
  const parts = split(input);
  if (!parts) return null;
  const from = findCurrency(parts[1]);
  const to = findCurrency(parts[2]);
  return from && to && from !== to ? { amount: parts[0], from, to } : null;
}

/** `rates` — сколько рублей стоит одна единица валюты. */
export function exchange({ amount, from, to }: Conversion, rates: Record<string, number>): number | null {
  const source = from === "RUB" ? 1 : rates[from];
  const target = to === "RUB" ? 1 : rates[to];
  return source && target ? (amount * source) / target : null;
}
