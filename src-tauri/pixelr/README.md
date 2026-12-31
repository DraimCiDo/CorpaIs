# pixelr

Части [PixelR](https://github.com/Rover1218/PixelR) (Rover1218 и участники, Apache License 2.0), на которых работает большое окно «Диспетчер» в CorpaIs. Лицензия — в [LICENSE](LICENSE), уведомление авторов — в [NOTICE](NOTICE). Папка `dialog`, о которой говорит NOTICE, сюда не входит.

Взято из `src/taskmgr`: `about`, `calc`, `details`, `disks`, `endtask`, `holding`, `leaks`, `parts`, `sampler`, `services`, `sockets`, `startup`, `sys`, `tasks`, `threads`, `words`; из `src` — `signed`.

Что изменено:

- окна, рисование, настройки и история за 30 дней не перенесены: окно в CorpaIs своё;
- подписи и сообщения переведены на русский, `words` сокращён;
- `Metric` переехал в `parts`, `DriveHeat` — в `disks`, слова об утечке собирает окно;
- `lib.rs` написан заново.

Собирается только в Windows. Проверка: `cargo test -p pixelr` в `src-tauri`.
