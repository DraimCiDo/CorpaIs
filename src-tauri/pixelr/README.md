# pixelr

Части [PixelR](https://github.com/Rover1218/PixelR) (Rover1218 и участники, Apache License 2.0), на которых работают окна «Диспетчер» и «Файлы» в CorpaIs. Лицензия — в [LICENSE](LICENSE), уведомление авторов — в [NOTICE](NOTICE). Папка `dialog`, о которой говорит NOTICE, сюда не входит.

Взято из `src/taskmgr`: `about`, `calc`, `details`, `disks`, `endtask`, `holding`, `leaks`, `parts`, `sampler`, `services`, `sockets`, `startup`, `sys`, `tasks`, `threads`, `words`; из `src/files` — `archive`, `bin`, `copy`, `erase`, `folder`, `foreign`, `index`, `journal`, `kinds`, `map`, `ops`, `order`, `query`, `rename`, `same`, `shell`, `sizes`, `squeeze`, `sync`, `tags`, `watch`; из `src` — `signed`.

Что изменено:

- окна, рисование, настройки и история за 30 дней не перенесены: окно в CorpaIs своё;
- подписи и сообщения переведены на русский, `words` сокращён;
- `Metric` переехал в `parts`, `DriveHeat` — в `disks`, слова об утечке собирает окно;
- поиск не различает регистр и в русских именах и понимает русские уточнения, метки из него убраны; имя, набранное целиком, идёт первым;
- `bin` заранее отвечает, пропадут ли файлы насовсем (`loses`): корзина может быть выключена;
- у `map` осталось чтение: раскладку рисует окно, прошлые карты не хранятся;
- `sync` работает только по кнопке, постоянная синхронизация (`syncing`) не перенесена; `Plan::rows` рассказывает о плане построчно;
- `kept` сокращён, место для данных ему называет программа (`keep_in`);
- `files/mod.rs` и `lib.rs` написаны заново.

Собирается только в Windows. Проверка: `cargo test -p pixelr` в `src-tauri`.
