<p align="center">
  <a href="README.md">English</a> ·
  <a href="README.fa.md">فارسی</a> ·
  <a href="README.ar.md">العربية</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <strong>Русский</strong>
</p>

# Jointelly MT6890 Control

[![Version](https://img.shields.io/badge/version-v1.0.0-1f6feb?style=flat-square)](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-3fb950?style=flat-square)](LICENSE)
[![Stack](https://img.shields.io/badge/Rust%20%2B%20Tauri%20v2-orange?style=flat-square)](https://v2.tauri.app)
[![Platforms](https://img.shields.io/badge/Windows%20%7C%20Linux-6e7681?style=flat-square)](#скачать-и-начать)

Лёгкое нативное десктоп-приложение (~6.8 МБ, ~8 МБ ОЗУ в трее) для управления и RF-диагностики 5G/4G-модемов **Jointelly MT6890**. Отделяет проблемы локального звена (`ПК ↔ Модем`) от сотовой сети (`Модем ↔ Интернет`) через штатный OpenWrt `ubus` RPC.

## Возможности

- **Точная RF-телеметрия MT6890:** Живые `RSRP`, `RSRQ`, **истинный `SINR`** (шаг `0.25 dB` из `cellReg.qr_sinr` / `dev_info` в обход битого `ss_sinr`), `CQI`, `PCI`, `ARFCN`, `TA`, агрегация CA и ширина полосы (`dl_bw`).
- **Микшер диапазонов и пресеты:** Выбор `FULL` или любых LTE-бэндов (`B1/B3/B7/B8/B20/B28/B38/B40/B41/B42`) + RAT (`Только 4G`, `4G/3G`, `5G NSA`, `5G SA`, `Авто`); сохранение и запуск пресетов из окна или трея.
- **Авто-диапазон по приложению:** Опциональный мониторинг процесса (5 с) — блокирует нужные RAT/бэнды при запуске программы/игры и возвращает прежние после паузы.
- **Двухточечные тесты и скан бэндов:** **Быстрый тест** измеряет простой пинг (`шлюз`, `1.1.1.1`, 2-я цель), UDP DNS без кэша, 4-поточный DL/UL с одновременным буферблоатом `GW/WAN` (`A+..F`) и опц. прокси. **Скан бэндов** тестирует одиночные бэнды и топ-связки CA с гарантированным откатом.
- **Наведение, Wi-Fi и ADB-модем:** Живой замер (1.5–2 с) с удержанием пика (`Wi-Fi ПК`, `USB-телефон`, `Сотовый модема`), RSSI по антеннам роутера, асимметрия/разброс, обрывы за 24 ч и запуск USB-модема Android в 1 клик (`rndis`).
- **Настраиваемый UI и 5 языков:** Подсказки при наведении в стиле GPU-Z, перетаскивание и скрытие карточек, темы **Система / Тёмная / Светлая**, размеры текста **Компактный / Обычный / Крупный** и языки **EN / FA / AR / ZH / RU**.

## Скачать и начать

1. Скачайте из [**Releases**](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases): портативный `.exe` / установщик NSIS для Windows или `.deb` / `.AppImage` для Linux (проверка по `SHA256SUMS.txt`).
2. Запустите → **Configure Modem Login** (или ⚙️) → введите LAN IP модема (`192.168.70.1`), логин и пароль → **Проверить** → **Сохранить**.
3. Пароли хранятся только локально в `secrets.json` (доступ лишь текущему пользователю); запросы к модему всегда идут напрямую (`.no_proxy()`).

> **Примечания:** Неподписанные сборки на Windows вызывают SmartScreen (**Подробнее → Выполнить в любом случае**). Для сканирования соседних Wi-Fi в Windows 11 требуется включить **Службы геолокации**.

## Горячие клавиши

`F5` / `Ctrl+R` Обновить · `Ctrl+P` Живой пинг · `Ctrl+M` Наведение · `Ctrl+H` История · `Esc` Закрыть окно

## Совместимость и безопасность

- Проверено на **Jointelly MT6890** (`JY_21H01_U1_v1.20`). Только штатные HTTPS-методы `ubus` — без перепрошивки и правок NVRAM.
- Другая прошивка? Откройте [отчёт о прошивке](.github/ISSUE_TEMPLATE/firmware-report.md).

## Сборка из исходников

Требуются Rust (stable), Node.js 22+, `pnpm` (в Linux также `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`).

```bash
pnpm install --frozen-lockfile && pnpm tauri build
```

## Лицензия

[MIT](LICENSE)
