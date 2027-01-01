import { tr, language } from "../islandI18n";
import { CSSProperties, FormEvent, ReactNode, memo, useState } from "react";
import { MapPin, Plus, RefreshCw, Trash2 } from "lucide-react";
import { current } from "../settings";
import { useStore } from "../store";
import { typingProps } from "../typing";
import { WeatherIcon } from "../WeatherIcon";
import { City, Forecast, Kind, describe, placesStore, searchCities, summary, temperature, useForecast, windName } from "../weather";

const weekday = () => new Intl.DateTimeFormat(language(), { weekday: "short" });
const millimetres = (value: number) => (value >= 0.05 ? tr(`${value.toFixed(1).replace(".", language() === "ru" ? "," : ".")} мм`, `${value.toFixed(1).replace(".", language() === "ru" ? "," : ".")} mm`) : "");
const clock = (iso: string) => iso.slice(11, 16);

export function Search({ onDone, onError }: { onDone: () => void; onError: (message: string) => void }) {
  const [name, setName] = useState("");
  const [found, setFound] = useState<City[] | null>(null);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    try {
      setFound(await searchCities(name.trim()));
    } catch (error) {
      onError(String(error));
    }
  };
  const add = (city: City) => {
    placesStore.set(({ cities }) => {
      const rest = cities.filter((c) => c.lat !== city.lat || c.lon !== city.lon);
      return { cities: [...rest, city], current: rest.length };
    });
    setName("");
    setFound(null);
    onDone();
  };

  return (
    <div className="city-search">
      <form className="search" onSubmit={submit}>
        <MapPin size={16} />
        <input {...typingProps} value={name} placeholder={tr("Название города, затем Enter", "City name, then Enter")} onChange={(e) => setName(e.target.value)} />
      </form>
      {found?.length === 0 && <p className="dim">{tr("Такой город не нашёлся", "City not found")}</p>}
      {found?.map((city) => (
        <button key={`${city.lat},${city.lon}`} className="card" onClick={() => add(city)}>
          <strong>{city.name}</strong> <span className="dim">{city.region}</span>
        </button>
      ))}
    </div>
  );
}

function Tile({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="card weather-tile">
      <h2>{title}</h2>
      {children}
    </div>
  );
}

function Tiles({ forecast }: { forecast: Forecast }) {
  const { now, days, hours } = forecast;
  const today = days[0];
  const minutes = (iso: string) => Number(iso.slice(11, 13)) * 60 + Number(iso.slice(14, 16));
  const sun = Math.max(0, Math.min(1, (minutes(now.time) - minutes(today.sunrise)) / (minutes(today.sunset) - minutes(today.sunrise))));
  const up = minutes(now.time) >= minutes(today.sunrise) && minutes(now.time) <= minutes(today.sunset);
  const wettest = Math.max(1, ...hours.map((h) => h.precipitation));
  const fahrenheit = current().units === "f";
  // Обычные пределы у поверхности: 720…790 мм рт. ст.
  const pressure = Math.max(0, Math.min(1, (now.pressure - 720) / 70));
  const change = now.pressureChange;

  return (
    <div className="weather-tiles">
      <Tile title={tr("Ветер", "Wind")}>
        <div className="wind">
          <svg className="compass" viewBox="0 0 48 48" aria-hidden>
            <circle cx="24" cy="24" r="22.5" />
            {([[tr("С", "N"), 24, 10], [tr("В", "E"), 40.5, 26.5], [tr("Ю", "S"), 24, 43.5], [tr("З", "W"), 7.5, 26.5]] as const).map(([name, x, y]) => <text key={name} x={x} y={y}>{name}</text>)}
            <g style={{ transform: `rotate(${now.direction + 180}deg)` }}>
              <path d="M24 9 27.6 24 24 21.8 20.4 24Z" />
              <path className="tail" d="M24 22v15" />
            </g>
          </svg>
          <p>
            <strong>{Math.round(fahrenheit ? now.wind * 2.237 : now.wind)}</strong> {fahrenheit ? "mph" : tr("м/с", "m/s")}
            <span className="dim">{windName(now.direction).replace("-", "-\u200b")}</span>
          </p>
        </div>
      </Tile>
      <Tile title={tr("Влажность", "Humidity")}>
        <p><strong>{Math.round(now.humidity)}%</strong></p>
        <span className="humidity"><i style={{ width: `${now.humidity}%` }} /></span>
        <span className="dim tile-end">{tr("Точка росы", "Dew point")} {temperature(now.dewPoint)}</span>
      </Tile>
      <Tile title={tr("Давление", "Pressure")}>
        <div className="wind">
          <svg className="gauge" viewBox="0 0 60 36" aria-hidden>
            <path d="M5 32a25 25 0 0 1 50 0" />
            <path className="value" d="M5 32a25 25 0 0 1 50 0" pathLength={100} strokeDasharray={`${pressure * 100} 100`} />
            <g style={{ transform: `rotate(${pressure * 180 - 90}deg)` }}><path className="needle" d="M30 32V14" /></g>
            <circle cx="30" cy="32" r="3" />
          </svg>
          <p><strong>{Math.round(now.pressure)}</strong><span className="dim">{tr("мм рт. ст.", "mmHg")}</span></p>
        </div>
        <span className="dim tile-end">{change > 0.7 ? tr("↑ растёт", "↑ rising") : change < -0.7 ? tr("↓ падает", "↓ falling") : tr("Почти не меняется", "Nearly unchanged")}</span>
      </Tile>
      <Tile title={tr("Солнце", "Sun")}>
        <svg viewBox="0 0 100 40" className="sun-path" aria-hidden>
          <path className="horizon" d="M2 34H98" />
          <path d="M5 34Q50 -28 95 34" />
          <circle className={up ? "is-up" : undefined} cx={5 + 90 * sun} cy={34 - 124 * sun * (1 - sun)} r="4" />
        </svg>
        <span className="dim sun-times">
          <span>↑ {clock(today.sunrise)}</span>
          <span>↓ {clock(today.sunset)}</span>
        </span>
      </Tile>
      <Tile title={tr("Осадки", "Precipitation")}>
        <p><strong>{today.precipitation.toFixed(1).replace(/\.0$/, "").replace(".", language() === "ru" ? "," : ".")}</strong> {tr("мм сегодня", "mm today")}</p>
        <div className="rain" aria-hidden>
          {hours.map((h) => (
            <i key={h.time} className={h.precipitation >= 0.05 ? "is-wet" : undefined} style={{ height: `max(2px, ${(h.precipitation / wettest) * 100}%)` }} />
          ))}
        </div>
      </Tile>
      <Tile title={tr("УФ-индекс", "UV index")}>
        <p><strong>{Math.round(now.uv)}</strong> {now.uv < 3 ? tr("низкий", "low") : now.uv < 6 ? tr("умеренный", "moderate") : tr("высокий", "high")}</p>
        <span className="uv"><i style={{ left: `${Math.min(100, now.uv * 9)}%` }} /></span>
        {days[1] && <span className="dim tile-end">{tr("Завтра до", "Tomorrow up to")} {Math.round(days[1].uv)}</span>}
      </Tile>
    </div>
  );
}

const part = (i: number, salt: number) => (((i + 1) * 0.618034 * salt) % 1);

/** Снег, дождь, звёзды или облака поверх неба. */
const Falling = memo(function Falling({ kind, day }: { kind: Kind; day: boolean }) {
  const look = kind === "snow" ? "snow" : kind === "rain" || kind === "drizzle" || kind === "storm" ? "drops"
    : (kind === "clear" || kind === "partly") && !day ? "stars" : null;
  const count = look === "drops" ? (kind === "drizzle" ? 14 : 30) : 24;
  return (
    <div className="falling" aria-hidden>
      {kind === "storm" && <b />}
      {look && Array.from({ length: count }, (_, i) => {
        const time = look === "snow" ? 5 + part(i, 3) * 5 : look === "drops" ? 0.7 + part(i, 3) * 0.5 : 2 + part(i, 3) * 4;
        return (
          <i
            key={i}
            className={`is-${look}`}
            style={{
              left: `${part(i, 1) * 104 - 2}%`,
              "--size": `${1.5 + part(i, 7) * 2.6}px`,
              ...(look === "stars" ? { top: `${part(i, 5) * 62}%` } : {}),
              animationDuration: `${time}s`,
              animationDelay: `${-part(i, 11) * time}s`,
            } as CSSProperties}
          />
        );
      })}
      {day && (kind === "clear" || kind === "partly") && <u />}
    </div>
  );
});

export function Weather({ onError }: { onError: (message: string) => void }) {
  const { cities } = useStore(placesStore);
  const { city, forecast, error, refresh } = useForecast();
  const [adding, setAdding] = useState(false);
  const [week, setWeek] = useState(false);

  if (!city || adding) {
    return (
      <div className="column">
        <Search onDone={() => setAdding(false)} onError={onError} />
        {city && <button className="card" onClick={() => setAdding(false)}>{tr("Назад", "Back")}</button>}
        {!city && <p className="empty">{tr("Выберите город. Он не определяется по вашему адресу в сети.", "Choose a city. Your network address is not used to determine it.")}</p>}
      </div>
    );
  }

  const remove = () =>
    placesStore.set((p) => ({ cities: p.cities.filter((c) => c !== city), current: 0 }));
  const sky = forecast ? `sky is-${describe(forecast.now.code).kind}${forecast.now.day ? "" : " is-night"}` : "sky";

  return (
    <div className="weather">
      <section className={sky}>
        {forecast && <Falling kind={describe(forecast.now.code).kind} day={forecast.now.day} />}
        <header>
          <MapPin size={14} />
          <strong className="line">{city.name}</strong>
          <button title={tr("Обновить", "Refresh")} onClick={refresh}><RefreshCw size={14} /></button>
        </header>
        {forecast ? (
          <>
            <WeatherIcon code={forecast.now.code} day={forecast.now.day} size={52} />
            <p className="degrees">{temperature(forecast.now.temperature)}</p>
            <strong>{describe(forecast.now.code).title}</strong>
            <span>{tr("Ощущается как", "Feels like")} {temperature(forecast.now.feels)}</span>
            <span>{tr("Сегодня", "Today")} {temperature(forecast.days[0].min)}…{temperature(forecast.days[0].max)}</span>
          </>
        ) : (
          <p>{error || tr("Загружаю…", "Loading…")}</p>
        )}
        {forecast && <p className="sky-summary">{summary(forecast)}</p>}
        <nav className="city-list">
          {cities.length > 1 &&
            cities.map((c, i) => (
              <button
                key={`${c.lat},${c.lon}`}
                aria-pressed={c === city}
                onClick={() => placesStore.set((p) => ({ ...p, current: i }))}
              >
                {c.name}
              </button>
            ))}
          <button title={tr("Добавить город", "Add city")} onClick={() => setAdding(true)}><Plus size={14} /></button>
          <button title={tr("Убрать этот город", "Remove this city")} onClick={remove}><Trash2 size={14} /></button>
        </nav>
        <small>{tr("Данные Open-Meteo.com", "Data from Open-Meteo.com")}</small>
      </section>

      {forecast && (
        <div className="column">
          <div className="card forecast">
            <ul>
              {week
                ? forecast.days.map((d, i) => (
                    <li key={d.date}>
                      <span className={i ? "dim week-day" : "week-day"}>{i ? weekday().format(new Date(`${d.date}T12:00`)) : tr("Сегодня", "Today")}</span>
                      <WeatherIcon code={d.code} size={24} />
                      <span><strong>{temperature(d.max)}</strong> <span className="dim">{temperature(d.min)}</span></span>
                      <span className="wet">{millimetres(d.precipitation)}</span>
                    </li>
                  ))
                : forecast.hours.map((h, i) => (
                    <li key={h.time}>
                      <span className="dim">{i === 0 ? tr("Сейчас", "Now") : clock(h.time)}</span>
                      <WeatherIcon code={h.code} day={h.day} size={24} />
                      <strong>{temperature(h.temperature)}</strong>
                      <span className="wet">{millimetres(h.precipitation)}</span>
                    </li>
                  ))}
            </ul>
            <div className="switch">
              <button aria-pressed={!week} onClick={() => setWeek(false)}>{tr("Часы", "Hours")}</button>
              <button aria-pressed={week} onClick={() => setWeek(true)}>{tr("Неделя", "Week")}</button>
            </div>
          </div>
          <Tiles forecast={forecast} />
        </div>
      )}
    </div>
  );
}
