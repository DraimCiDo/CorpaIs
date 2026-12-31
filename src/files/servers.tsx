// Окошки серверов: добавить, войти, признать ключ.
import { useState } from "react";
import { call } from "../bridge";
import Select from "../Select";
import { Dialog } from "./dialogs";
import { nameOf } from "./model";

/** Общее для входа и добавления: пока программа отвечает, повторно не нажать. */
function useEnter(done: (address: string) => void) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const enter = (what: { address: string; user: string; password: string; keep: boolean }) => {
    setBusy(true);
    setError("");
    call("fx_server_enter", { ...what, user: what.user || null, password: what.password || null }).then(done, (e) => {
      setError(String(e));
      setBusy(false);
    });
  };
  return { busy, error, enter };
}

const KINDS: [string, string][] = [["sftp", "SFTP — через SSH"], ["ftps", "FTPS — с шифрованием"], ["ftp", "FTP — без защиты"]];

export function ServerDialog({ close, done }: { close: () => void; done: (address: string) => void }) {
  const [way, setWay] = useState({ kind: "sftp", host: "", user: "", password: "" });
  const { busy, error, enter } = useEnter(done);
  const host = way.host.trim();
  const address = host.includes("://") ? host : `${way.kind}://${host}`;
  return (
    <Dialog title="Новый сервер" action="Подключиться" ready={Boolean(host) && !busy} close={close} go={() => enter({ address, user: way.user, password: way.password, keep: true })}>
      <label>Адрес<input value={way.host} placeholder="example.com или example.com:2222" spellCheck={false} onChange={(e) => setWay({ ...way, host: e.target.value })} /></label>
      <Select label="Вид соединения" value={way.kind} options={KINDS} onChange={(kind) => setWay({ ...way, kind })} />
      <div className="fx-pair">
        <label>Имя<input value={way.user} autoComplete="off" spellCheck={false} onChange={(e) => setWay({ ...way, user: e.target.value })} /></label>
        <label>Пароль<input type="password" autoComplete="off" value={way.password} onChange={(e) => setWay({ ...way, password: e.target.value })} /></label>
      </div>
      <p>{error ? <span className="is-warning">{error}</span> : way.kind === "sftp" ? "Если на компьютере есть ключ SSH, пароль не нужен. Пароль хранит сама Windows." : way.kind === "ftp" ? "По FTP пароль и файлы идут открыто: их увидит любой по дороге. Лучше SFTP или FTPS." : "Пароль хранит сама Windows."}</p>
    </Dialog>
  );
}

export function SignIn({ address, user, wrong, close, done }: { address: string; user: string; wrong: boolean; close: () => void; done: (address: string) => void }) {
  const [who, setWho] = useState({ user, password: "" });
  const { busy, error, enter } = useEnter(done);
  return (
    <Dialog title={`Вход: ${nameOf(address.replace(/(:\/\/[^/]*).*/, "$1"))}`} action="Войти" ready={Boolean(who.user.trim() && who.password) && !busy} close={close} go={() => enter({ address, ...who, keep: false })}>
      {(error || wrong) && <p className="is-warning">{error || "Имя или пароль не подошли"}</p>}
      <label>Имя<input value={who.user} autoComplete="off" spellCheck={false} onChange={(e) => setWho({ ...who, user: e.target.value })} /></label>
      <label>Пароль<input type="password" autoComplete="off" value={who.password} onChange={(e) => setWho({ ...who, password: e.target.value })} /></label>
      <p>Пароль хранит сама Windows.</p>
    </Dialog>
  );
}

export function NewKey({ address, print, close, done }: { address: string; print: string; close: () => void; done: () => void }) {
  const [error, setError] = useState("");
  return (
    <Dialog title="Незнакомый сервер" action="Это он" danger close={close} go={() => void call("fx_server_trust", { address, print }).then(done, (e) => setError(String(e)))}>
      <p>К «{nameOf(address.replace(/(:\/\/[^/]*).*/, "$1"))}» вы подключаетесь впервые. Вот отпечаток его ключа:</p>
      <p><code>{print}</code></p>
      <p>{error ? <span className="is-warning">{error}</span> : "Сверьте его с тем, что дал владелец сервера. Если когда-нибудь ключ окажется другим, CorpaIs не подключится."}</p>
    </Dialog>
  );
}
