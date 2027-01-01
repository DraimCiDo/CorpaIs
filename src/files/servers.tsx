import { tr } from "../i18n";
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

const KINDS = (): [string, string][] => [["sftp", tr("SFTP — через SSH", "SFTP — over SSH")], ["ftps", tr("FTPS — с шифрованием", "FTPS — encrypted")], ["ftp", tr("FTP — без защиты", "FTP — insecure")]];

export function ServerDialog({ close, done }: { close: () => void; done: (address: string) => void }) {
  const [way, setWay] = useState({ kind: "sftp", host: "", user: "", password: "" });
  const { busy, error, enter } = useEnter(done);
  const host = way.host.trim();
  const address = host.includes("://") ? host : `${way.kind}://${host}`;
  return (
    <Dialog title={tr("Новый сервер", "New server")} action={tr("Подключиться", "Connect")} ready={Boolean(host) && !busy} close={close} go={() => enter({ address, user: way.user, password: way.password, keep: true })}>
      <label>{tr("Адрес", "Address")}<input value={way.host} placeholder={tr("example.com или example.com:2222", "example.com or example.com:2222")} spellCheck={false} onChange={(e) => setWay({ ...way, host: e.target.value })} /></label>
      <Select label={tr("Вид соединения", "Connection type")} value={way.kind} options={KINDS()} onChange={(kind) => setWay({ ...way, kind })} />
      <div className="fx-pair">
        <label>{tr("Имя", "Name")}<input value={way.user} autoComplete="off" spellCheck={false} onChange={(e) => setWay({ ...way, user: e.target.value })} /></label>
        <label>{tr("Пароль", "Password")}<input type="password" autoComplete="off" value={way.password} onChange={(e) => setWay({ ...way, password: e.target.value })} /></label>
      </div>
      <p>{error ? <span className="is-warning">{error}</span> : way.kind === "sftp" ? tr("Если на компьютере есть ключ SSH, пароль не нужен. Пароль хранит сама Windows.", "An SSH key on this computer can be used instead of a password. Windows stores the password.") : way.kind === "ftp" ? tr("По FTP пароль и файлы идут открыто: их увидит любой по дороге. Лучше SFTP или FTPS.", "FTP sends the password and files in plain text: anyone along the way can read them. Prefer SFTP or FTPS.") : tr("Пароль хранит сама Windows.", "Windows stores the password.")}</p>
    </Dialog>
  );
}

export function SignIn({ address, user, wrong, close, done }: { address: string; user: string; wrong: boolean; close: () => void; done: (address: string) => void }) {
  const [who, setWho] = useState({ user, password: "" });
  const { busy, error, enter } = useEnter(done);
  return (
    <Dialog title={tr(`Вход: ${nameOf(address.replace(/(:\/\/[^/]*).*/, "$1"))}`, `Sign in: ${nameOf(address.replace(/(:\/\/[^/]*).*/, "$1"))}`)} action={tr("Войти", "Sign in")} ready={Boolean(who.user.trim() && who.password) && !busy} close={close} go={() => enter({ address, ...who, keep: false })}>
      {(error || wrong) && <p className="is-warning">{error || tr("Имя или пароль не подошли", "Incorrect username or password")}</p>}
      <label>{tr("Имя", "Name")}<input value={who.user} autoComplete="off" spellCheck={false} onChange={(e) => setWho({ ...who, user: e.target.value })} /></label>
      <label>{tr("Пароль", "Password")}<input type="password" autoComplete="off" value={who.password} onChange={(e) => setWho({ ...who, password: e.target.value })} /></label>
      <p>{tr("Пароль хранит сама Windows.", "Windows stores the password.")}</p>
    </Dialog>
  );
}

export function NewKey({ address, print, close, done }: { address: string; print: string; close: () => void; done: () => void }) {
  const [error, setError] = useState("");
  return (
    <Dialog title={tr("Незнакомый сервер", "Unknown server")} action={tr("Это он", "Trust this server")} danger close={close} go={() => void call("fx_server_trust", { address, print }).then(done, (e) => setError(String(e)))}>
      <p>{tr("К «", "This is your first connection to “")}{nameOf(address.replace(/(:\/\/[^/]*).*/, "$1"))}{tr("» вы подключаетесь впервые. Вот отпечаток его ключа:", "”. Here is its key fingerprint:")}</p>
      <p><code>{print}</code></p>
      <p>{error ? <span className="is-warning">{error}</span> : tr("Сверьте его с тем, что дал владелец сервера. Если когда-нибудь ключ окажется другим, CorpaIs не подключится.", "Compare it with the fingerprint provided by the server owner. If the key ever changes, CorpaIs will not connect.")}</p>
    </Dialog>
  );
}
