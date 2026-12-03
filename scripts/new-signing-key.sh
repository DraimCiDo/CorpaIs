#!/usr/bin/env bash
# Новый ключ подписи обновлений. Запускается один раз владельцем репозитория:
#   bash scripts/new-signing-key.sh
# Закрытый ключ остаётся в ~/.tauri и уходит в секреты GitHub Actions, открытый
# записывается в src-tauri/tauri.conf.json (это изменение нужно закоммитить).
# Нужны node, выполненный `npm install` и gh с выполненным входом.
set -euo pipefail
cd "$(dirname "$0")/.."

repo=${CORPAIS_REPO:-DraimCiDo/CorpaIs}
key=${CORPAIS_KEY:-$HOME/.tauri/corpais.key}
tauri=node_modules/@tauri-apps/cli/tauri.js

[ -f "$tauri" ] || { echo "Сначала выполните: npm install" >&2; exit 1; }
gh auth status >/dev/null 2>&1 || { echo "Сначала выполните: gh auth login" >&2; exit 1; }
[ ! -e "$key" ] || { echo "Ключ $key уже есть. Переименуйте его или задайте CORPAIS_KEY." >&2; exit 1; }

read -rsp "Придумайте пароль ключа: " password; echo
read -rsp "Повторите пароль: " again; echo
[ -n "$password" ] || { echo "Пароль не может быть пустым" >&2; exit 1; }
[ "$password" = "$again" ] || { echo "Пароли не совпали" >&2; exit 1; }

umask 077
mkdir -p "$(dirname "$key")"
node "$tauri" signer generate --ci -w "$key" -p "$password" >/dev/null

# Значения передаются через стандартный ввод и не попадают в историю команд.
gh secret set TAURI_SIGNING_PRIVATE_KEY --repo "$repo" < "$key"
printf '%s' "$password" | gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo "$repo"

node -e '
const fs = require("fs");
const path = "src-tauri/tauri.conf.json";
const pubkey = fs.readFileSync(process.argv[1], "utf8").trim();
const text = fs.readFileSync(path, "utf8").replace(/("pubkey": ")[^"]*(")/, (_, a, b) => a + pubkey + b);
fs.writeFileSync(path, text);
' "$key.pub"

echo
echo "Готово. Секреты записаны в $repo, открытый ключ — в src-tauri/tauri.conf.json."
echo "СОХРАНИТЕ КОПИЮ файла $key и пароля (например, в менеджере паролей):"
echo "без них установленные копии перестанут принимать обновления."
