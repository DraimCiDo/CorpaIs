# pixelr

Части [PixelR](https://github.com/Rover1218/PixelR) (Rover1218 и участники, Apache License 2.0), на которых работают окна «Диспетчер» и «Файлы» в CorpaIs. Лицензия — в [LICENSE](LICENSE), уведомление авторов — в [NOTICE](NOTICE). Папка `dialog`, о которой говорит NOTICE, сюда не входит.

Взято из `src/taskmgr`: `about`, `calc`, `details`, `disks`, `endtask`, `holding`, `leaks`, `parts`, `sampler`, `services`, `sockets`, `startup`, `sys`, `tasks`, `threads`, `words`; из `src/files` — `archive`, `away`, `bin`, `copy`, `erase`, `folder`, `foreign`, `half`, `index`, `journal`, `kinds`, `map`, `ops`, `order`, `query`, `rename`, `same`, `server`, `sftp`, `shell`, `sizes`, `squeeze`, `sync`, `tags`, `unfinished`, `watch`; из `src` — `signed`, `usage`, `network`, `defaults` (здесь `instead`), `stand_in` (здесь `standin`).

Что изменено:

- окна, рисование и настройки не перенесены: окно в CorpaIs своё;
- подписи и сообщения переведены на русский, `words` сокращён;
- `Metric` переехал в `parts`, `DriveHeat` — в `disks`, слова об утечке собирает окно;
- поиск не различает регистр и в русских именах и понимает русские уточнения, метки из него убраны; имя, набранное целиком, идёт первым;
- `bin` заранее отвечает, пропадут ли файлы насовсем (`loses`): корзина может быть выключена;
- у `map` осталось чтение: раскладку рисует окно, прошлые карты не хранятся;
- `sync` работает только по кнопке, постоянная синхронизация (`syncing`) не перенесена; `Plan::rows` рассказывает о плане построчно;
- `usage` хранит только дни, без часов; `network` отвечает, кому из программ принадлежит чужой счётчик; замер раз в минуту делает `tally`, он написан заново;
- `instead` не трогает значок «Сеть», пишет в реестр свою пометку, ждёт изменений без опроса и меняет только то, о чём попросили в настройках; `standin` ведёт к запущенному CorpaIs, а без него открывает диспетчер Windows;
- `server` остался без облачных дисков через rclone; адрес `sftp://сервер/` значит самый верх, а `sftp://сервер` — свою папку;
- `away` говорит на своём языке (`corpais/away/1`) и с PixelR не соединяется;
- `kept` сокращён, место для данных ему называет программа (`keep_in`);
- `files/mod.rs` и `lib.rs` написаны заново.

Собирается только в Windows. Проверка: `cargo test -p pixelr` в `src-tauri`.
