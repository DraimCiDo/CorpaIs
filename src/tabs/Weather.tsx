import { FormEvent, ReactNode, useState } from "react";
import { MapPin, Plus, RefreshCw, Trash2 } from "lucide-react";
import { current } from "../settings";
import { useStore } from "../store";
import { typingProps } from "../typing";
import { WeatherIcon } from "../WeatherIcon";
import { City, Forecast, describe, placesStore, searchCities, temperature, useForecast, windName } from "../weather";

const weekday = new Intl.DateTimeFormat("ru-RU", { weekday: "short", day: "numeric" });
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
        <input {...typingProps} value={name} placeholder="Название города, затем Enter" onChange={(e) => setName(e.target.value)} />
      </form>
      {found?.length === 0 && <p className="dim">Такой город не нашёлся</p>}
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
  const wettest = Math.max(1, ...hours.map((h) => h.precipitation));

  return (
    <div className="weather-tiles">
      <Tile title="Ветер">
        <div className="wind">
          <span className="compass"><i style={{ transform: `rotate(${now.direction + 180}deg)` }}>↑</i></span>
          <p><strong>{Math.round(current().units === "f" ? now.wind * 2.237 : now.wind)}</strong> {current().units === "f" ? "mph" : "м/с"}</p>
        </div>
        <span className="line dim">{windName(now.direction)}</span>
      </Tile>
      <Tile title="Влажность">
        <p><strong>{Math.round(now.humidity)}%</strong></p>
        <span className="track"><i style={{ width: `${now.humidity}%` }} /></span>
        <span className="dim">Точка росы {temperature(now.dewPoint)}</span>
      </Tile>
      <Tile title="Давление">
        <p><strong>{Math.round(now.pressure)}</strong></p>
        <span className="dim">мм рт. ст.</span>
      </Tile>
      <Tile title="Солнце">
        <svg viewBox="0 0 100 48" className="sun-path" aria-hidden>
          <path d="M5 44 Q50 -36 95 44" />
          <circle cx={5 + 90 * sun} cy={44 - 160 * sun * (1 - sun)} r="4" />
        </svg>
        <span className="dim sun-times">
          <span>↑ {clock(today.sunrise)}</span>
          <span>↓ {clock(today.sunset)}</span>
        </span>
      </Tile>
      <Tile title="Осадки">
        <p><strong>{today.precipitation.toFixed(1).replace(".", ",")}</strong> мм за сутки</p>
        <div className="rain" aria-hidden>
          {hours.map((h) => (
            <i key={h.time} style={{ height: `${Math.max(4, (h.precipitation / wettest) * 100)}%` }} />
          ))}
        </div>
      </Tile>
      <Tile title="УФ-индекс">
        <p><strong>{Math.round(now.uv)}</strong> {now.uv < 3 ? "низкий" : now.uv < 6 ? "умеренный" : "высокий"}</p>
        <span className="uv"><i style={{ left: `${Math.min(100, now.uv * 9)}%` }} /></span>
        {days[1] && <span className="dim">Завтра до {Math.round(days[1].uv)}</span>}
      </Tile>
    </div>
  );
}

export function Weather({ onError }: { onError: (message: string) => void }) {
  const { cities } = useStore(placesStore);
  const { city, forecast, error, refresh } = useForecast();
  const [adding, setAdding] = useState(false);
  const [week, setWeek] = useState(false);

  if (!city || adding) {
    return (
      <div className="column">
        <Search onDone={() => setAdding(false)} onError={onError} />
        {city && <button className="card" onClick={() => setAdding(false)}>Назад</button>}
        {!city && <p className="empty">Выберите город. Он не определяется по вашему адресу в сети.</p>}
      </div>
    );
  }

  const remove = () =>
    placesStore.set((p) => ({ cities: p.cities.filter((c) => c !== city), current: 0 }));
  const sky = forecast ? `sky is-${describe(forecast.now.code).kind}${forecast.now.day ? "" : " is-night"}` : "sky";

  return (
    <div className="weather">
      <section className={sky}>
        <header>
          <MapPin size={14} />
          <strong className="line">{city.name}</strong>
          <button title="Обновить" onClick={refresh}><RefreshCw size={14} /></button>
        </header>
        {forecast ? (
          <>
            <WeatherIcon code={forecast.now.code} day={forecast.now.day} size={46} />
            <p className="degrees">{temperature(forecast.now.temperature)}</p>
            <strong>{describe(forecast.now.code).title}</strong>
            <span>Ощущается как {temperature(forecast.now.feels)}</span>
            <span>Сегодня {temperature(forecast.days[0].min)}…{temperature(forecast.days[0].max)}</span>
          </>
        ) : (
          <p>{error || "Загружаю…"}</p>
        )}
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
          <button title="Добавить город" onClick={() => setAdding(true)}><Plus size={14} /></button>
          <button title="Убрать этот город" onClick={remove}><Trash2 size={14} /></button>
        </nav>
        <small>Данные Open-Meteo.com</small>
      </section>

      {forecast && (
        <div className="column">
          <div className="card forecast">
            <ul>
              {week
                ? forecast.days.map((d) => (
                    <li key={d.date}>
                      <span className="dim">{weekday.format(new Date(`${d.date}T12:00`))}</span>
                      <WeatherIcon code={d.code} />
                      <strong>{temperature(d.max)}</strong>
                      <span className="dim">{temperature(d.min)}</span>
                    </li>
                  ))
                : forecast.hours.map((h, i) => (
                    <li key={h.time}>
                      <span className="dim">{i === 0 ? "Сейчас" : clock(h.time)}</span>
                      <WeatherIcon code={h.code} />
                      <strong>{temperature(h.temperature)}</strong>
                      <span className="wet">{h.precipitation ? `${h.precipitation.toFixed(1).replace(".", ",")} мм` : ""}</span>
                    </li>
                  ))}
            </ul>
            <div className="switch">
              <button aria-pressed={!week} onClick={() => setWeek(false)}>Часы</button>
              <button aria-pressed={week} onClick={() => setWeek(true)}>Неделя</button>
            </div>
          </div>
          <Tiles forecast={forecast} />
        </div>
      )}
    </div>
  );
}
