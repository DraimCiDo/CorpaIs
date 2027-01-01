import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { pageTarget, quickPanelSize, systemPages } from "./quickControls";

const mock = vi.hoisted(() => ({ reads: [] as string[], answers: {} as Record<string, unknown> }));
vi.mock("../bridge", () => ({ call: (name: string) => { mock.reads.push(name); return mock.answers[name]; }, inTauri: false }));
vi.mock("../platform", () => ({ linux: false }));
vi.mock("./useControlReading", () => ({ useControlReading: (read: () => unknown, _: number, active = true) => [active ? read() : undefined, () => {}] }));
const { Controls } = await import("./Controls");

describe("быстрые настройки верхнего острова", () => {
  it("вмещаются в доступное место с учётом масштаба, а не только в WebView шириной 1000", () => {
    expect(quickPanelSize(1920,1080,100)).toEqual({width:752,height:366});
    expect(quickPanelSize(800,600,200)).toEqual({width:376,height:268});
    expect(quickPanelSize(600,320,100)).toEqual({width:576,height:288});
  });
  it("не запускает страницы Windows в Linux без нативного обработчика", () => {
    for (const [k,v] of Object.entries(systemPages)) {
      const key = k as keyof typeof systemPages;
      expect(pageTarget(key,false)).toBe(v);
      expect(pageTarget(key,true)).toBe(["network","networks","bluetooth"].includes(k) ? v : null);
    }
  });
  it("не опрашивает оборудование в свёрнутой пилюле", () => {
    mock.reads = [];
    expect(renderToStaticMarkup(<Controls active={false} onError={() => {}}/>)).toBe("");
    expect(mock.reads).toEqual([]);
  });
  it("собирает первую страницу из настоящих значений и отличает ссылки от переключателей", () => {
    mock.reads = [];
    mock.answers = {switches:{wifi:true, wifiName:"My SSID", network:"Work VPN", bluetooth:false, dark:false}, volume:{level:62, muted:false,device:"USB"}, brightness:[{name:"Internal",level:80}], battery:{percent:84,charging:false}};
    const html = renderToStaticMarkup(<Controls active onError={() => {}}/>);
    for (const label of ["Громкость","Яркость","My SSID","Bluetooth","Режим полёта","Субтитры","84%","Страница плиток 2"]) expect(html).toContain(label);
    expect(html).not.toContain("Work VPN");
    expect(html).toMatch(/aria-label="Wi-Fi"[^>]+aria-pressed="true"/);
    expect(html).toMatch(/aria-label="Bluetooth"[^>]+aria-pressed="false"/);
    expect(html.match(/<button[^>]+aria-label="Открыть параметры: Режим полёта"[^>]*>/)?.[0]).not.toContain("aria-pressed");
    expect(mock.reads).not.toContain("bluetooth_devices");
    expect(mock.reads).not.toContain("app_volumes");
  });
  it("не придумывает проценты или активную радиосвязь без данных", () => {
    mock.answers = {switches:{wifi:null,bluetooth:null,network:"Ethernet",dark:false}, brightness:[],volume:null,battery:null};
    const html = renderToStaticMarkup(<Controls active onError={() => {}}/>);
    expect(html).toContain("Ethernet");
    expect(html).toContain("Регулировка монитора недоступна");
    expect(html).toMatch(/aria-label="Bluetooth"[^>]+disabled/);
    expect(html).not.toMatch(/<output[^>]*>\d+%/);
  });
});
