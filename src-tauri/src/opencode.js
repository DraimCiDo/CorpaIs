// Создан CorpaIs: состояние opencode и запросы разрешений на острове.
// Удаляется кнопкой «Отключить» в «Настройки → ИИ-агенты».
import { spawn } from "node:child_process"

const ISLAND = "__CORPAIS__"

/** Запускает остров-посредник; `answer` получает то, что он напечатал. */
function tell(kind, input, answer) {
  const child = spawn(ISLAND, ["--agent-event", "opencode", kind], {
    stdio: ["pipe", "pipe", "ignore"],
    windowsHide: true,
  })
  let output = ""
  child.stdout.on("data", (piece) => (output += piece))
  child.on("error", () => {})
  child.stdin.on("error", () => {})
  child.on("close", () => {
    if (!answer || !output) return
    try {
      answer(JSON.parse(output).hookSpecificOutput.decision.behavior)
    } catch {}
  })
  child.stdin.end(JSON.stringify(input))
  return child
}

const STATES = {
  "session.execution.started": "working",
  "session.execution.succeeded": "done",
  "session.execution.failed": "done",
  "session.execution.interrupted": "done",
  "session.deleted": "ended",
}

export default {
  id: "corpais",
  async setup(ctx) {
    const stop = new AbortController()
    const asked = new Map()
    void (async () => {
      const types = [...Object.keys(STATES), "permission.asked", "permission.replied"]
      for await (const { type, data } of ctx.event.subscribe({ types, signal: stop.signal })) {
        const base = { session_id: data.sessionID, cwd: ctx.location.directory }
        if (type === "permission.asked") {
          const input = {
            ...base,
            tool_name: data.action,
            tool_input: { command: data.resources.join("\n"), description: data.message },
          }
          const child = tell("ask", input, (behavior) => {
            const decision = behavior === "allow" ? "once" : "reject"
            ctx.permission.reply({ sessionID: data.sessionID, requestID: data.id, decision }).catch(() => {})
          })
          asked.set(data.id, child)
          child.on("close", () => asked.delete(data.id))
        } else if (type === "permission.replied") {
          // Ответили в самом opencode: карточка больше не нужна.
          asked.get(data.requestID)?.kill()
        } else {
          tell(STATES[type], base)
        }
      }
    })().catch(() => {})
    return () => {
      stop.abort()
      for (const child of asked.values()) child.kill()
    }
  },
}
