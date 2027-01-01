//! ИИ-агенты на острове: Claude Code, Codex и opencode сообщают, что делают,
//! и спрашивают разрешения.
//!
//! Агент по своим хукам запускает `corpais.exe --agent-event <агент> <событие>` и
//! передаёт описание на stdin. Состояния («работает», «закончил») процесс кладёт
//! файлом в папку `agents` и сразу выходит. Для запроса разрешения или вопроса он
//! ждёт ответа с острова и печатает его агенту. Нет ответа, остров закрыт или
//! выбрано «В терминале» — процесс молчит, и агент спрашивает сам, как обычно.
//! Молчание никогда не означает согласия.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, State};

use crate::data::DataDir;

const FLAG: &str = "--agent-event";
const FOLDER: &str = "agents";
const ALIVE: &str = "alive";
/// Сколько запрос ждёт ответа на острове, потом его задаёт сам агент.
const PATIENCE: Duration = Duration::from_secs(120);
/// Запас, чтобы агент не оборвал хук раньше, чем тот сдастся сам.
const HOOK_TIMEOUT: u64 = 135;
/// Процесс, который ждёт, обновляет свой файл; старше этого — его уже нет.
const STALE: Duration = Duration::from_secs(4);
/// Команду длиннее нельзя показать целиком, а значит, нельзя и разрешить с острова.
const MAX_DETAIL: usize = 6000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Agent {
    Claude,
    Codex,
    Opencode,
}

impl Agent {
    const ALL: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Opencode];

    fn id(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Opencode => "opencode",
        }
    }

    fn find(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    /// Событие хука, условие на инструмент и слово, с которым он запускает нас.
    fn hooks(self) -> &'static [(&'static str, Option<&'static str>, &'static str)] {
        match self {
            Agent::Claude => &[
                ("UserPromptSubmit", None, "working"),
                ("Notification", None, "waiting"),
                ("Stop", None, "done"),
                ("SessionEnd", None, "ended"),
                ("PermissionRequest", None, "ask"),
                ("PreToolUse", Some("AskUserQuestion"), "question"),
            ],
            Agent::Codex => &[
                ("UserPromptSubmit", None, "working"),
                ("Stop", None, "done"),
                ("PermissionRequest", None, "ask"),
            ],
            // У opencode не хуки, а модуль: см. opencode.js.
            Agent::Opencode => &[],
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct AgentEvent {
    agent: String,
    /// «working», «waiting», «done» или «ended».
    state: String,
    session: String,
    project: String,
    message: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Choice {
    label: String,
    description: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Question {
    text: String,
    multiple: bool,
    options: Vec<Choice>,
}

/// Запрос, который ждёт ответа.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Ask {
    id: String,
    agent: String,
    session: String,
    project: String,
    /// Инструмент: «Bash», «Edit», «mcp__github__create_issue».
    tool: String,
    /// Зачем это агенту, его словами.
    reason: String,
    /// Что именно будет сделано: команда или правка.
    detail: String,
    /// `detail` показан не полностью.
    cut: bool,
    questions: Vec<Question>,
    /// Сколько всего ждём, секунды.
    patience: u64,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(tag = "choice", rename_all = "lowercase")]
pub enum Reply {
    Allow,
    Deny,
    /// Пусть агент спросит сам.
    Terminal,
    /// Ответы по порядку вопросов.
    Answers { answers: Vec<String> },
}

fn data_dir() -> Option<PathBuf> {
    match std::env::var_os("CORPAIS_DATA_DIR") {
        Some(dir) => Some(dir.into()),
        None => crate::settings::default_data_dir(),
    }
}

fn short(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn text<'a>(input: &'a Value, key: &str) -> &'a str {
    input[key].as_str().unwrap_or_default()
}

/// Последняя папка пути, в разделителях обеих систем: путь приходит от агента.
fn project(input: &Value) -> String {
    let name = text(input, "cwd").split(['/', '\\']).rfind(|part| !part.is_empty());
    short(name.unwrap_or_default(), 60)
}

fn read_event(agent: Agent, state: &str, input: &Value) -> Option<AgentEvent> {
    ["working", "waiting", "done", "ended"].contains(&state).then(|| AgentEvent {
        agent: agent.id().into(),
        state: state.into(),
        session: short(text(input, "session_id"), 100),
        project: project(input),
        message: short(text(input, "message"), 200),
    })
}

/// Что агент собирается сделать, человеческим видом.
fn describe(tool: &str, input: &Value) -> String {
    let path = ["file_path", "notebook_path", "path"]
        .iter()
        .map(|key| text(input, key))
        .find(|p| !p.is_empty())
        .unwrap_or_default();
    let lines = |sign: &str, body: &str| -> String {
        body.lines().map(|line| format!("\n{sign} {line}")).collect()
    };
    match tool {
        "Edit" => format!("{path}{}{}", lines("-", text(input, "old_string")), lines("+", text(input, "new_string"))),
        "Write" => format!("{path}{}", lines("+", text(input, "content"))),
        "ExitPlanMode" => text(input, "plan").into(),
        _ if input["command"].is_string() => text(input, "command").into(),
        _ if input["url"].is_string() && input.as_object().is_some_and(|o| o.len() <= 2) => text(input, "url").into(),
        _ => serde_json::to_string_pretty(input).unwrap_or_default(),
    }
}

fn questions(input: &Value) -> Option<Vec<Question>> {
    let list = input["questions"].as_array()?;
    let found: Vec<Question> = list
        .iter()
        .map(|q| Question {
            text: text(q, "question").into(),
            multiple: q["multiSelect"].as_bool().unwrap_or(false),
            options: q["options"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|o| Choice {
                    label: text(o, "label").into(),
                    description: text(o, "description").into(),
                })
                .collect(),
        })
        .collect();
    let usable = !found.is_empty()
        && found.iter().all(|q| !q.text.is_empty() && !q.options.is_empty() && q.options.iter().all(|o| !o.label.is_empty()));
    usable.then_some(found)
}

fn read_ask(agent: Agent, kind: &str, id: String, input: &Value) -> Option<Ask> {
    let tool = text(input, "tool_name");
    let arguments = &input["tool_input"];
    let questions = match kind {
        "question" => questions(arguments)?,
        // На вопрос отвечают в карточке вопроса; разрешать его отдельно незачем.
        "ask" if tool == "AskUserQuestion" || tool.is_empty() => return None,
        "ask" => Vec::new(),
        _ => return None,
    };
    let detail = if questions.is_empty() { describe(tool, arguments) } else { String::new() };
    Some(Ask {
        id,
        agent: agent.id().into(),
        session: short(text(input, "session_id"), 100),
        project: project(input),
        tool: short(tool, 100),
        reason: short(text(arguments, "description"), 200),
        cut: detail.chars().count() > MAX_DETAIL,
        detail: short(&detail, MAX_DETAIL),
        questions,
        patience: PATIENCE.as_secs(),
    })
}

/// Ответ в том виде, в каком его ждёт агент. `None` — промолчать.
fn answer(agent: Agent, input: &Value, reply: &Reply) -> Option<Value> {
    let arguments = &input["tool_input"];
    let decision = |decision: Value| {
        json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
    };
    match reply {
        Reply::Terminal => None,
        Reply::Allow if text(input, "tool_name") == "ExitPlanMode" => {
            // Без самого плана Claude Code такое разрешение не принимает.
            Some(decision(json!({ "behavior": "allow", "updatedInput": arguments })))
        }
        Reply::Allow => Some(decision(json!({ "behavior": "allow" }))),
        Reply::Deny => Some(decision(json!({ "behavior": "deny", "message": "Пользователь запретил это на острове CorpaIs" }))),
        Reply::Answers { answers } if agent == Agent::Claude => {
            let list = arguments["questions"].as_array()?;
            if list.len() != answers.len() {
                return None;
            }
            let answers: Map<String, Value> = list
                .iter()
                .zip(answers)
                .map(|(q, a)| (text(q, "question").to_string(), json!(a)))
                .collect();
            let mut updated = arguments.clone();
            updated["answers"] = Value::Object(answers);
            Some(json!({ "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "allow",
                "updatedInput": updated,
            } }))
        }
        Reply::Answers { .. } => None,
    }
}

fn age(path: &Path) -> Option<Duration> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(SystemTime::now().duration_since(modified).unwrap_or_default())
}

fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// Через временный файл: читающий не увидит половину.
fn put(path: &Path, value: &impl Serialize) -> std::io::Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_vec(value)?)?;
    fs::rename(&temporary, path)
}

/// Отметка «остров запущен». Не пустая: пустая запись в пустой файл не меняет
/// его время в Windows, и агенты решили бы, что острова нет.
fn beat(alive: &Path) {
    let _ = fs::write(alive, unique());
}

pub fn release_waiters(dir: &DataDir) { let _ = fs::remove_file(dir.0.join(FOLDER).join(ALIVE)); }

fn island_alive(folder: &Path) -> bool {
    age(&folder.join(ALIVE)).is_some_and(|age| age < STALE)
}

/// Кладёт запрос и ждёт ответа. Файлы убирает за собой.
fn wait_reply(folder: &Path, ask: &Ask) -> Option<Reply> {
    let asked = folder.join(format!("{}.ask", ask.id));
    let replied = folder.join(format!("{}.reply", ask.id));
    put(&asked, ask).ok()?;
    let started = Instant::now();
    let mut touched = Instant::now();
    let reply = loop {
        if let Some(reply) = fs::read(&replied).ok().and_then(|data| serde_json::from_slice(&data).ok()) {
            break Some(reply);
        }
        if started.elapsed() > PATIENCE || !island_alive(folder) {
            break None;
        }
        if touched.elapsed() > Duration::from_secs(1) {
            touched = Instant::now();
            touch(&asked);
        }
        thread::sleep(Duration::from_millis(120));
    };
    let _ = fs::remove_file(&asked);
    let _ = fs::remove_file(&replied);
    reply
}

/// Имя файла, которое не повторится и сортируется по времени.
fn unique() -> String {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    format!("{:020}-{}", now.as_nanos(), std::process::id())
}

/// Вызывается до запуска приложения. `true` — это был вызов из хука.
pub fn handle_hook_call() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(FLAG) {
        return false;
    }
    let first = args.next().unwrap_or_default();
    // До версии 0.12 агент был один и не назывался.
    let (agent, kind) = match Agent::find(&first) {
        Some(agent) => (agent, args.next().unwrap_or_default()),
        None => (Agent::Claude, first),
    };
    let mut raw = String::new();
    let _ = std::io::stdin().take(4 * 1024 * 1024).read_to_string(&mut raw);
    // PowerShell может поставить в начало метку порядка байтов.
    let input: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap_or_default();
    let _ = run_hook(agent, &kind, &input);
    true
}

fn run_hook(agent: Agent, kind: &str, input: &Value) -> Option<()> {
    let dir = data_dir()?;
    let folder = dir.join(FOLDER);
    // Остров не запущен: не копим файлы и не задерживаем агента.
    if !island_alive(&folder) {
        return None;
    }
    let settings = crate::settings::load(&DataDir(dir));
    if !settings.island_enabled { return None; }
    if let Some(event) = read_event(agent, kind, input) {
        return put(&folder.join(format!("{}.event", unique())), &event).ok();
    }
    if !settings.ev_agents || !settings.agent_ask {
        return None;
    }
    let ask = read_ask(agent, kind, unique(), input)?;
    let reply = wait_reply(&folder, &ask)?;
    let output = answer(agent, input, &reply)?;
    let mut out = std::io::stdout();
    out.write_all(output.to_string().as_bytes()).ok()?;
    out.flush().ok()
}

fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == extension))
        .collect();
    found.sort();
    found
}

/// Запросы, чьи процессы ещё ждут. Брошенные файлы удаляются.
fn pending(folder: &Path) -> Vec<Ask> {
    files(folder, "ask")
        .into_iter()
        .filter_map(|path| {
            if age(&path).is_none_or(|age| age > STALE) {
                let _ = fs::remove_file(&path);
                return None;
            }
            // Ответ уже дан, процесс вот-вот его заберёт.
            if path.with_extension("reply").exists() {
                return None;
            }
            serde_json::from_slice(&fs::read(&path).ok()?).ok()
        })
        .collect()
}

pub fn watch(app: AppHandle, dir: PathBuf) {
    thread::spawn(move || {
        let folder = dir.join(FOLDER);
        let _ = fs::create_dir_all(&folder);
        // Прежний способ передачи состояния.
        let _ = fs::remove_file(dir.join("agent.json"));
        // Случившееся до запуска не показывается.
        for kind in ["event", "ask", "reply", "tmp"] {
            for old in files(&folder, kind) {
                let _ = fs::remove_file(old);
            }
        }
        let alive = folder.join(ALIVE);
        let mut last: Vec<Ask> = Vec::new();
        let mut ticks = 0u32;
        let mut was_enabled = false;
        loop {
            let enabled = crate::settings::island_enabled(&app);
            if enabled && (!was_enabled || ticks % 5 == 0) {
                beat(&alive);
            } else if !enabled && (was_enabled || ticks == 0) {
                let _ = fs::remove_file(&alive);
            }
            was_enabled = enabled;
            ticks = ticks.wrapping_add(1);
            for path in files(&folder, "event") {
                let event = fs::read(&path)
                    .ok()
                    .and_then(|data| serde_json::from_slice::<AgentEvent>(&data).ok());
                let _ = fs::remove_file(&path);
                if let Some(event) = event {
                    let _ = app.emit("agent", event);
                }
            }
            let asks = pending(&folder);
            if asks != last {
                let _ = app.emit("agent-asks", &asks);
                last = asks;
            }
            thread::sleep(Duration::from_millis(200));
        }
    });
}

#[tauri::command(async)]
pub fn agent_asks(dir: State<'_, DataDir>) -> Vec<Ask> {
    pending(&dir.0.join(FOLDER))
}

/// Ответ человека. Вызывается только кнопками карточки.
#[tauri::command(async)]
pub fn agent_reply(id: String, reply: Reply, dir: State<'_, DataDir>, app: AppHandle) -> Result<(), String> {
    if !crate::settings::island_enabled(&app) {
        return Err(crate::i18n::tr("Остров отключён", "Dynamic Island is disabled").into());
    }
    let folder = dir.0.join(FOLDER);
    // Имя приходит из интерфейса: только то, что мы сами и создали.
    let ask = pending(&folder)
        .into_iter()
        .find(|ask| ask.id == id)
        .ok_or(crate::i18n::tr("Агент уже не ждёт ответа", "The agent is no longer waiting for a response"))?;
    if ask.cut && reply == Reply::Allow {
        return Err(crate::i18n::tr("Команда показана не полностью: разрешите её в терминале", "The full command is not displayed: approve it in the terminal").into());
    }
    put(&folder.join(format!("{}.reply", ask.id)), &reply).map_err(|e| e.to_string())
}

// Подключение: правка настроек самих агентов.

fn home() -> Result<PathBuf, String> {
    std::env::var_os("CORPAIS_AGENT_HOME")
        .or_else(|| std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }))
        .map(PathBuf::from)
        .ok_or_else(|| crate::i18n::tr("Не найдена домашняя папка", "Home directory not found").into())
}

/// Папка настроек агента: её наличие значит, что агент установлен.
fn agent_folder(agent: Agent) -> Result<PathBuf, String> {
    // Для проверок папка всегда берётся из указанного дома.
    let own = |name: &str| match std::env::var_os("CORPAIS_AGENT_HOME") {
        Some(_) => None,
        None => std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from),
    };
    Ok(match agent {
        Agent::Claude => match own("CLAUDE_CONFIG_DIR") {
            Some(dir) => dir,
            None => home()?.join(".claude"),
        },
        Agent::Codex => match own("CODEX_HOME") {
            Some(dir) => dir,
            None => home()?.join(".codex"),
        },
        Agent::Opencode => match own("XDG_CONFIG_HOME") {
            Some(dir) => dir.join("opencode"),
            None => home()?.join(".config").join("opencode"),
        },
    })
}

fn agent_file(agent: Agent) -> Result<PathBuf, String> {
    let folder = agent_folder(agent)?;
    Ok(match agent {
        Agent::Claude => folder.join("settings.json"),
        Agent::Codex => folder.join("hooks.json"),
        Agent::Opencode => folder.join("plugins").join("corpais.js"),
    })
}

fn command_line(agent: Agent, exe: &str, kind: &str) -> String {
    let line = format!("\"{exe}\" {FLAG} {} {kind}", agent.id());
    // Codex в Windows запускает хуки через PowerShell. Программу с окнами тот
    // не ждёт и вывод её не читает, пока вывод никуда не направлен.
    if agent == Agent::Codex && cfg!(windows) {
        format!("& {line} | Out-String -Stream")
    } else {
        line
    }
}

fn is_ours(entry: &Value) -> bool {
    entry["hooks"].as_array().is_some_and(|hooks| {
        hooks
            .iter()
            .any(|h| h["command"].as_str().is_some_and(|c| c.contains(FLAG)))
    })
}

/// Добавляет или убирает только свои строки, остальное не трогает.
fn edit(agent: Agent, mut settings: Value, exe: Option<&str>) -> Result<Value, String> {
    let root = settings
        .as_object_mut()
        .ok_or(crate::i18n::tr("Файл настроек агента устроен неожиданно", "The agent settings file has an unexpected structure"))?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or(crate::i18n::tr("Раздел hooks устроен неожиданно", "The hooks section has an unexpected structure"))?;
    for (event, matcher, kind) in agent.hooks() {
        let list = hooks.entry(*event).or_insert_with(|| json!([]));
        let list = list.as_array_mut().ok_or(crate::i18n::tr("Раздел hooks устроен неожиданно", "The hooks section has an unexpected structure"))?;
        list.retain(|entry| !is_ours(entry));
        if let Some(exe) = exe {
            let waits = matches!(*kind, "ask" | "question");
            let mut entry = json!({ "hooks": [{
                "type": "command",
                "command": command_line(agent, exe, kind),
                "timeout": if waits { HOOK_TIMEOUT } else { 5 },
            }] });
            if let Some(matcher) = matcher {
                entry["matcher"] = json!(matcher);
            }
            list.push(entry);
        }
        if list.is_empty() {
            hooks.remove(*event);
        }
    }
    if hooks.is_empty() {
        root.remove("hooks");
    }
    Ok(settings)
}

fn read_settings(path: &Path) -> Result<Value, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| crate::trf!("{} содержит ошибку, поэтому не изменён", "{} contains an error and was not changed", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}

fn executable() -> Result<String, String> {
    #[cfg(windows)]
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    let exe = crate::linux::settings::executable()?;
    // Claude Code запускает хуки через bash, поэтому косые черты прямые.
    Ok(exe.to_string_lossy().replace('\\', "/"))
}

const OPENCODE: &str = include_str!("opencode.js");

fn opencode_module(exe: &str) -> String {
    OPENCODE.replace("\"__CORPAIS__\"", &json!(exe).to_string())
}

#[derive(Serialize)]
pub struct AgentStatus {
    id: &'static str,
    installed: bool,
    /// «off», «old» (подключён прежней версией: без ответов) или «on».
    state: &'static str,
    file: String,
}

fn status(agent: Agent, exe: &str) -> Result<AgentStatus, String> {
    let path = agent_file(agent)?;
    let state = match fs::read_to_string(&path) {
        Err(_) => "off",
        Ok(text) if agent == Agent::Opencode => {
            if text == opencode_module(exe) { "on" } else if text.contains(FLAG) { "old" } else { "off" }
        }
        Ok(text) if !text.contains(FLAG) => "off",
        // Совпало с тем, что получилось бы заново, — всё на месте.
        Ok(_) => match read_settings(&path).and_then(|now| Ok((edit(agent, now.clone(), Some(exe))?, now))) {
            Ok((fresh, now)) if same(&fresh, &now) => "on",
            _ => "old",
        },
    };
    Ok(AgentStatus {
        id: agent.id(),
        installed: agent_folder(agent)?.is_dir(),
        state,
        file: path.to_string_lossy().into_owned(),
    })
}

/// Порядок записей внутри события не важен: рядом бывают чужие хуки.
fn same(a: &Value, b: &Value) -> bool {
    let ours = |v: &Value| -> Vec<String> {
        let mut found: Vec<String> = v["hooks"]
            .as_object()
            .into_iter()
            .flatten()
            .flat_map(|(event, list)| {
                list.as_array()
                    .into_iter()
                    .flatten()
                    .filter(|e| is_ours(e))
                    .map(move |e| format!("{event}{e}"))
            })
            .collect();
        found.sort();
        found
    };
    ours(a) == ours(b)
}

#[tauri::command(async)]
pub fn agent_status() -> Result<Vec<AgentStatus>, String> {
    let exe = executable()?;
    Agent::ALL.into_iter().map(|agent| status(agent, &exe)).collect()
}

/// Меняет настройки агента. Вызывается только кнопкой в настройках.
#[tauri::command(async)]
pub fn agent_connect(id: String, on: bool) -> Result<(), String> {
    let agent = Agent::find(&id).ok_or(crate::i18n::tr("Неизвестный агент", "Unknown agent"))?;
    let path = agent_file(agent)?;
    let exe = executable()?;
    if agent == Agent::Opencode {
        // Весь файл наш, но чужой с тем же именем не затирается.
        if fs::read_to_string(&path).is_ok_and(|text| !text.contains(FLAG)) {
            return Err(crate::trf!("{} создан не CorpaIs, поэтому не изменён", "{} was not created by CorpaIs and was not changed", path.display()));
        }
        if !on {
            return match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        return fs::write(&path, opencode_module(&exe)).map_err(|e| e.to_string());
    }
    let before = read_settings(&path)?;
    let after = edit(agent, before, on.then_some(exe.as_str()))?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        fs::copy(&path, path.with_extension("json.corpais-backup")).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&after).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("json.corpais-tmp");
    fs::write(&temporary, text).map_err(|e| e.to_string())?;
    fs::rename(&temporary, &path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(tool: &str, input: Value) -> Option<Ask> {
        let kind = if tool == "AskUserQuestion" { "question" } else { "ask" };
        read_ask(Agent::Claude, kind, "1".into(), &json!({ "cwd": "C:\\dev\\shop", "tool_name": tool, "tool_input": input }))
    }

    #[test]
    fn every_beat_renews_the_mark() {
        let folder = std::env::temp_dir().join(format!("corpais-beat-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let alive = folder.join(ALIVE);
        beat(&alive);
        let old = SystemTime::now() - STALE * 2;
        fs::File::options().write(true).open(&alive).unwrap().set_modified(old).unwrap();
        assert!(!island_alive(&folder));
        beat(&alive);
        assert!(island_alive(&folder));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn connecting_and_disconnecting_keeps_other_settings() {
        for agent in [Agent::Claude, Agent::Codex] {
            let original = json!({
                "model": "x",
                "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "mine.sh" }] }] }
            });
            let connected = edit(agent, original.clone(), Some("C:/c.exe")).unwrap();
            assert_eq!(connected["hooks"]["Stop"].as_array().unwrap().len(), 2);
            let twice = edit(agent, connected.clone(), Some("C:/c.exe")).unwrap();
            assert_eq!(twice, connected);
            assert_eq!(edit(agent, connected, None).unwrap(), original);
        }
    }

    #[test]
    fn a_connection_from_an_older_version_is_noticed() {
        let old = json!({ "hooks": { "Stop": [{ "hooks": [
            { "type": "command", "command": "\"C:/c.exe\" --agent-event done", "timeout": 5 }
        ] }] } });
        let fresh = edit(Agent::Claude, old.clone(), Some("C:/c.exe")).unwrap();
        assert!(!same(&fresh, &old));
        assert!(same(&edit(Agent::Claude, fresh.clone(), Some("C:/c.exe")).unwrap(), &fresh));
    }

    #[test]
    fn hook_input_becomes_a_short_event() {
        let input = json!({ "cwd": "C:\\dev\\shop", "message": "Нужно разрешение", "session_id": "s" });
        let event = read_event(Agent::Claude, "waiting", &input).unwrap();
        assert_eq!((event.project.as_str(), event.message.as_str()), ("shop", "Нужно разрешение"));
        assert!(read_event(Agent::Claude, "approve", &input).is_none());
    }

    #[test]
    fn a_request_shows_exactly_what_will_run() {
        let command = ask("Bash", json!({ "command": "git push", "description": "Отправить" })).unwrap();
        assert_eq!((command.detail.as_str(), command.reason.as_str(), command.cut), ("git push", "Отправить", false));
        let edit = ask("Edit", json!({ "file_path": "a.rs", "old_string": "x", "new_string": "y\nz" })).unwrap();
        assert_eq!(edit.detail, "a.rs\n- x\n+ y\n+ z");
        assert!(ask("Bash", json!({ "command": "x".repeat(MAX_DETAIL + 1) })).unwrap().cut);
    }

    #[test]
    fn replies_match_what_agents_expect() {
        let bash = json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } });
        assert!(answer(Agent::Claude, &bash, &Reply::Terminal).is_none());
        let allowed = answer(Agent::Codex, &bash, &Reply::Allow).unwrap();
        // Codex отвергает ответ с лишними полями.
        assert_eq!(allowed["hookSpecificOutput"]["decision"], json!({ "behavior": "allow" }));
        let denied = answer(Agent::Claude, &bash, &Reply::Deny).unwrap();
        assert_eq!(denied["hookSpecificOutput"]["decision"]["behavior"], "deny");

        let question = json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [
            { "question": "Ветка?", "options": [{ "label": "main" }, { "label": "dev" }] }
        ] } });
        let reply = Reply::Answers { answers: vec!["dev".into()] };
        let out = answer(Agent::Claude, &question, &reply).unwrap();
        let updated = &out["hookSpecificOutput"]["updatedInput"];
        assert_eq!(updated["answers"]["Ветка?"], "dev");
        assert_eq!(updated["questions"], question["tool_input"]["questions"]);
        // Число ответов не сошлось: лучше промолчать.
        assert!(answer(Agent::Claude, &question, &Reply::Answers { answers: vec![] }).is_none());
    }

    #[test]
    fn waiting_ends_with_the_reply_or_without_the_island() {
        let folder = std::env::temp_dir().join(format!("corpais-test-{}", unique()));
        fs::create_dir_all(&folder).unwrap();
        let request = Ask { id: "7".into(), ..ask("Bash", json!({ "command": "ls" })).unwrap() };
        // Острова нет: сразу без ответа.
        assert_eq!(wait_reply(&folder, &request), None);
        fs::write(folder.join(ALIVE), b"").unwrap();
        let (place, id) = (folder.clone(), request.id.clone());
        let user = thread::spawn(move || {
            while pending(&place).is_empty() {
                thread::sleep(Duration::from_millis(20));
            }
            put(&place.join(format!("{id}.reply")), &Reply::Allow).unwrap();
        });
        assert_eq!(wait_reply(&folder, &request), Some(Reply::Allow));
        user.join().unwrap();
        assert!(files(&folder, "ask").is_empty() && files(&folder, "reply").is_empty());
        fs::remove_dir_all(&folder).unwrap();
    }
    #[test]
    fn disabling_island_releases_pending_hook_without_synthesizing_an_answer() {
        let dir = DataDir(std::env::temp_dir().join(format!("corpais-switch-test-{}", unique())));
        let folder = dir.0.join(FOLDER);
        fs::create_dir_all(&folder).unwrap();
        let request = Ask { id: "off".into(), ..ask("Bash", json!({ "command": "ls" })).unwrap() };
        beat(&folder.join(ALIVE));
        let waiting = folder.clone();
        let hook = thread::spawn(move || wait_reply(&waiting, &request));
        for _ in 0..100 {
            if !pending(&folder).is_empty() { break; }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!pending(&folder).is_empty());
        release_waiters(&dir);
        assert_eq!(hook.join().unwrap(), None);
        assert!(files(&folder, "ask").is_empty() && files(&folder, "reply").is_empty());
        fs::remove_dir_all(&dir.0).unwrap();
    }

}
