# Радио в GTA VI (VODKA) с Rustify

Мод `vi_radio.asi` (github.com/c4k3ss/GTA-VI-Spotify-Radio, MIT) узнаёт только Spotify. `rustify.patch` учит его узнавать Rustify:

- плеер: Rustify, как только он замечен открытым, иначе Spotify. До конца игры больше не меняется (`src/player.rs`);
- звук: `Rustify.exe` (файлы с диска) и его `soloist.exe` (песни), карточка в Windows с именем `Rustify`;
- файл с диска узнаётся по номеру трека 0, список артистов берётся из карточки.

Правка сделана для v0.3.4-rc.2. В `vi_radio.toml` стоит `auto_update = off`, иначе мод сам заменит себя обычной версией.

## Собрать заново или под новую версию мода

В папке с исходниками мода:

    git fetch --depth 1 origin tag vX.Y.Z
    git switch -c rustify-X.Y.Z vX.Y.Z
    git apply --3way <папка Rustify>/tools/radio-mod/rustify.patch
    cd asi
    cargo test --release --locked
    cargo build --release --locked

Проверка с настоящим Rustify без игры (он открыт, на паузе, громкость маленькая):

    cargo test --release --lib the_station_plays_rustify -- --ignored --nocapture

Готовый `target/release/vi_radio.dll` кладётся как `%LOCALAPPDATA%\VODKA\mods\vi_radio.asi`, когда игра закрыта.
Рядом лежат обычный мод и его настройки: `vi_radio.asi.original`, `vi_radio.toml.original`.
