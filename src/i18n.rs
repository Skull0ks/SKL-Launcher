use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn as_str(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "ru" => Some(Lang::Ru),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

pub struct Strings {
    pub nick: &'static str,
    pub mcver: &'static str,
    pub snaps: &'static str,
    pub lver: &'static str,
    pub play: &'static str,
    pub download: &'static str,
    pub downloading: &'static str,
    pub starting: &'static str,
    pub openfolder: &'static str,
    pub loading: &'static str,
    pub showlog: &'static str,
    pub hidelog: &'static str,
    pub settings: &'static str,
    pub ram: &'static str,
    pub hide: &'static str,
    pub anim: &'static str,
    pub shared: &'static str,
    pub done: &'static str,
    pub language: &'static str,
    pub ready: &'static str,
    pub nick_err: &'static str,
    pub vers_wait: &'static str,
    pub no_lver: &'static str,
    pub installed_ok: &'static str,
    pub game_start: &'static str,
    pub log_launch: &'static str,
    pub game_run: &'static str,
    pub game_closed: &'static str,
    pub unpack_java: &'static str,
    pub java_bad: &'static str,
    pub java_fail: &'static str,
    pub forge_dl: &'static str,
    pub forge_inst: &'static str,
    pub fabric_dl: &'static str,
    pub of_dl: &'static str,
    pub of_patch: &'static str,
    pub dl_libs: &'static str,
    pub dl_assets: &'static str,
    pub newver: &'static str,
    pub background: &'static str,
    pub select_bg: &'static str,
    pub clear_bg: &'static str,
    pub update_available: &'static str,
    pub check_updates: &'static str,
    pub current_version: &'static str,
    pub latest_version: &'static str,
    pub update_btn: &'static str,
    pub update_downloading: &'static str,
    pub update_installing: &'static str,
    pub update_done: &'static str,
    pub update_error: &'static str,
    pub restart_required: &'static str,
    pub updating: &'static str,
}

pub const RU: Strings = Strings {
    nick: "НИК",
    mcver: "ВЕРСИЯ MINECRAFT",
    snaps: "Показывать снапшоты и старые версии",
    lver: "ВЕРСИЯ ЗАГРУЗЧИКА",
    play: "ИГРАТЬ",
    download: "СКАЧАТЬ",
    downloading: "СКАЧИВАЮ...",
    starting: "ЗАПУСК...",
    openfolder: "Открыть папку игры",
    loading: "Загрузка списка версий...",
    showlog: "показать лог ▾",
    hidelog: "скрыть лог ▴",
    settings: "Настройки",
    ram: "ОПЕРАТИВНАЯ ПАМЯТЬ",
    hide: "Прятать лаунчер, пока запущена игра",
    anim: "Анимированный фон",
    shared: "Общие моды, шейдеры и ресурспаки для всех версий",
    done: "Готово",
    language: "ЯЗЫК",
    ready: "Готово",
    nick_err: "Ник: 3–16 символов, только латиница, цифры и _",
    vers_wait: "Список версий ещё не загрузился.",
    no_lver: "Нет версии загрузчика для этой версии игры.",
    installed_ok: "Версия скачана. Можно играть!",
    game_start: "Игра запускается...",
    log_launch: "Запуск: ",
    game_run: "Игра запущена. Приятной игры!",
    game_closed: "Игра закрыта",
    unpack_java: "Распаковываю Java...",
    java_bad: "Скачанный файл Java повреждён. Запусти игру ещё раз.",
    java_fail: "Не удалось установить Java",
    forge_dl: "Скачиваю установщик Forge...",
    forge_inst: "Устанавливаю Forge (это может занять пару минут)...",
    fabric_dl: "Скачиваю Fabric...",
    of_dl: "Скачиваю OptiFine...",
    of_patch: "Патчу Minecraft под OptiFine...",
    dl_libs: "Скачиваю библиотеки...",
    dl_assets: "Скачиваю ресурсы...",
    newver: "Новые версии: ",
    background: "Фон",
    select_bg: "Выбрать фон",
    clear_bg: "Убрать фон",
    update_available: "Доступно обновление!",
    check_updates: "Проверить обновления",
    current_version: "Текущая версия",
    latest_version: "Последняя версия",
    update_btn: "Обновить",
    updating: "Обновление...",
    update_downloading: "Скачивание обновления...",
    update_installing: "Установка обновления...",
    update_done: "Обновление завершено!",
    update_error: "Ошибка обновления",
    restart_required: "Перезапустите лаунчер",
};

pub const EN: Strings = Strings {
    nick: "NICKNAME",
    mcver: "MINECRAFT VERSION",
    snaps: "Show snapshots and old versions",
    lver: "LOADER VERSION",
    play: "PLAY",
    download: "DOWNLOAD",
    downloading: "DOWNLOADING...",
    starting: "STARTING...",
    openfolder: "Open game folder",
    loading: "Loading version list...",
    showlog: "show log ▾",
    hidelog: "hide log ▴",
    settings: "Settings",
    ram: "MEMORY",
    hide: "Hide the launcher while the game is running",
    anim: "Animated background",
    shared: "Shared mods, shaders and packs for all versions",
    done: "Done",
    language: "LANGUAGE",
    ready: "Ready",
    nick_err: "Nickname: 3–16 characters, Latin letters, digits and _ only",
    vers_wait: "The version list has not loaded yet.",
    no_lver: "No loader version is available for this game version.",
    installed_ok: "Version downloaded. Ready to play!",
    game_start: "Launching the game...",
    log_launch: "Launching: ",
    game_run: "The game is running. Have fun!",
    game_closed: "Game closed",
    unpack_java: "Unpacking Java...",
    java_bad: "The downloaded Java file is damaged. Launch the game again.",
    java_fail: "Failed to install Java",
    forge_dl: "Downloading Forge installer...",
    forge_inst: "Installing Forge (this may take a couple of minutes)...",
    fabric_dl: "Downloading Fabric...",
    of_dl: "Downloading OptiFine...",
    of_patch: "Patching Minecraft for OptiFine...",
    dl_libs: "Downloading libraries...",
    dl_assets: "Downloading assets...",
    newver: "New versions: ",
    background: "Background",
    select_bg: "Select background",
    clear_bg: "Clear background",
    update_available: "Update available!",
    check_updates: "Check for updates",
    current_version: "Current version",
    latest_version: "Latest version",
    update_btn: "Update",
    updating: "Updating...",
    update_downloading: "Downloading update...",
    update_installing: "Installing update...",
    update_done: "Update complete!",
    update_error: "Update error",
    restart_required: "Restart launcher",
};

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::Ru => &RU,
        Lang::En => &EN,
    }
}

pub fn tr_ramfmt(lang: Lang, mb: u32) -> String {
    let gb = mb as f64 / 1024.0;
    match lang {
        Lang::Ru => format!("{} МБ  ({:.1} ГБ)", mb, gb),
        Lang::En => format!("{} MB  ({:.1} GB)", mb, gb),
    }
}

pub fn tr_raminfo(lang: Lang, total_mb: u64) -> String {
    let gb = total_mb as f64 / 1024.0;
    match lang {
        Lang::Ru => format!(
            "Всего ОЗУ в ПК: {:.1} ГБ. Для модов обычно хватает 4–6 ГБ.",
            gb
        ),
        Lang::En => format!(
            "Total RAM: {:.1} GB. 4–6 GB is usually enough for mods.",
            gb
        ),
    }
}

pub fn tr_dl_ver(lang: Lang, mc: &str) -> String {
    match lang {
        Lang::Ru => format!("Скачиваю описание версии {}...", mc),
        Lang::En => format!("Downloading version info {}...", mc),
    }
}

pub fn tr_dl_mc(lang: Lang, mc: &str) -> String {
    match lang {
        Lang::Ru => format!("Скачиваю Minecraft {}...", mc),
        Lang::En => format!("Downloading Minecraft {}...", mc),
    }
}

pub fn tr_dl_java(lang: Lang, major: u32) -> String {
    match lang {
        Lang::Ru => format!("Скачиваю Java {} (один раз)...", major),
        Lang::En => format!("Downloading Java {} (one time)...", major),
    }
}

pub fn tr_dl_java_pct(lang: Lang, major: u32, pct: u64, done_mb: f64, total_mb: f64, speed: f64) -> String {
    match lang {
        Lang::Ru => format!(
            "Скачиваю Java {}: {}% ({:.1} из {:.1} МБ, {:.1} МБ/с)",
            major, pct, done_mb, total_mb, speed
        ),
        Lang::En => format!(
            "Downloading Java {}: {}% ({:.1} of {:.1} MB, {:.1} MB/s)",
            major, pct, done_mb, total_mb, speed
        ),
    }
}

pub fn tr_dl_java_mb(lang: Lang, major: u32, done_mb: f64, speed: f64) -> String {
    match lang {
        Lang::Ru => format!("Скачиваю Java {}: {:.1} МБ ({:.1} МБ/с)", major, done_mb, speed),
        Lang::En => format!("Downloading Java {}: {:.1} MB ({:.1} MB/s)", major, done_mb, speed),
    }
}

pub fn tr_java_mirror(lang: Lang, host: &str) -> String {
    match lang {
        Lang::Ru => format!("Не удалось скачать Java ({}). Пробую другой источник...", host),
        Lang::En => format!("Could not download Java ({}). Trying another source...", host),
    }
}

pub fn tr_forge_fail(lang: Lang, code: i32) -> String {
    match lang {
        Lang::Ru => format!("Установщик Forge завершился с кодом {}. Смотри лог.", code),
        Lang::En => format!("Forge installer exited with code {}. See the log.", code),
    }
}

pub fn tr_of_fail(lang: Lang, code: i32) -> String {
    match lang {
        Lang::Ru => format!("Не удалось пропатчить OptiFine (код {})", code),
        Lang::En => format!("Failed to patch OptiFine (code {})", code),
    }
}

pub fn tr_share_fail(lang: Lang, name: &str) -> String {
    match lang {
        Lang::Ru => format!("Не удалось подключить общую папку {}", name),
        Lang::En => format!("Could not link shared folder {}", name),
    }
}

pub fn tr_share_err(lang: Lang, name: &str, err: &str) -> String {
    match lang {
        Lang::Ru => format!("Общая папка {}: {}", name, err),
        Lang::En => format!("Shared folder {}: {}", name, err),
    }
}

pub fn tr_skipped(lang: Lang, name: &str, err: &str) -> String {
    match lang {
        Lang::Ru => format!("Пропущено: {} ({})", name, err),
        Lang::En => format!("Skipped: {} ({})", name, err),
    }
}

pub fn tr_data_err(lang: Lang, err: &str) -> String {
    match lang {
        Lang::Ru => format!("Ошибка загрузки данных: {}", err),
        Lang::En => format!("Failed to load data: {}", err),
    }
}

pub fn tr_closed_code(lang: Lang, code: i32) -> String {
    match lang {
        Lang::Ru => format!(" (код {}, смотри лог)", code),
        Lang::En => format!(" (code {}, see the log)", code),
    }
}

pub fn tr_err(lang: Lang, err: &str) -> String {
    match lang {
        Lang::Ru => format!("Ошибка: {}", err),
        Lang::En => format!("Error: {}", err),
    }
}

pub fn tr_err_log(lang: Lang, err: &str) -> String {
    match lang {
        Lang::Ru => format!("ОШИБКА: {}", err),
        Lang::En => format!("ERROR: {}", err),
    }
}
