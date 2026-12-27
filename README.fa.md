<p align="center">
  <a href="README.md">English</a> ·
  <strong>فارسی</strong> ·
  <a href="README.ar.md">العربية</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ru.md">Русский</a>
</p>

<div dir="rtl">

# Jointelly MT6890 Control

[![Version](https://img.shields.io/badge/version-v1.0.0-1f6feb?style=flat-square)](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-3fb950?style=flat-square)](LICENSE)
[![Stack](https://img.shields.io/badge/Rust%20%2B%20Tauri%20v2-orange?style=flat-square)](https://v2.tauri.app)
[![Platforms](https://img.shields.io/badge/Windows%20%7C%20Linux-6e7681?style=flat-square)](#دانلود-و-شروع-سریع)

ابزار دسکتاپ سبک و بومی (~6.8 MB فایل اجرایی، ~8 MB رم در سینی سیستم) برای کنترل، قفل باند و عیب‌یابی تخصصی مودم‌های 5G/4G **Jointelly MT6890**. گلوگاه شبکه محلی (`PC ↔ Modem`) را از اینترنت سیم‌کارت (`Modem ↔ Internet`) از طریق رابط استاندارد OpenWrt `ubus` تفکیک می‌کند.

## قابلیت‌ها

- **خواندن دقیق RF:** نمایش زنده `RSRP`، `RSRQ`، **`SINR` واقعی** (دقت `0.25 dB` از `cellReg.qr_sinr` / `dev_info` با دور زدن باگ `ss_sinr`)، `CQI`، `PCI`، `ARFCN`، `TA`، ترکیب `CA` و پهنای کانال.
- **قفل باند و پریست شخصی:** انتخاب `FULL` یا هر ترکیب LTE (`B1/B3/B7/B8/B20/B28/B38/B40/B41/B42`) و RAT (`4G Only`، `4G/3G`، `5G NSA`، `5G SA`، `Auto`)؛ ذخیره و اعمال پریست از برنامه یا سینی سیستم.
- **تغییر خودکار باند با برنامه:** پایش اختیاری پروسه (هر 5 ثانیه) — هنگام اجرای برنامه/بازی روی باند هدف قفل می‌کند و پس از اتمام تاخیر، حالت قبل را برمی‌گرداند.
- **بنچمارک و اسکن باندها:** **تست سریع** شامل پینگ بیکار (`مودم`، `1.1.1.1`، هدف دوم)، DNS بدون کش، دانلود/آپلود 4 کاناله با بافربلوت هم‌زمان (`A+..F`) و پروکسی اختیاری. **اسکن باندها** تک‌باندها و ترکیب‌های CA را با بازگشت تضمینی تست می‌کند.
- **تنظیم آنتن، وای‌فای و تترینگ ADB:** سنجش زنده 1.5–2 ثانیه‌ای با ثبت اوج (وای‌فای PC، گوشی USB، سلولی مودم)، RSSI تک‌تک آنتن‌ها، عدم تقارن، قطعی‌های 24 ساعته و تترینگ تک‌کلیکی اندروید (`rndis`).
- **رابط منعطف و 5 زبانه:** راهنمای شناور روی هر گزینه، کارت‌های قابل جابه‌جایی/مخفی‌سازی، تم **سیستم / تیره / روشن**، اندازه متن **فشرده / عادی / بزرگ** و 5 زبان (`فارسی` با فونت بومی Vazirmatn، `EN / AR / ZH / RU`).

## دانلود و شروع سریع

1. از [**Releases**](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases) دریافت کنید: نسخه پرتابل/نصاب ویندوز (`.exe`) یا `.deb` / `.AppImage` لینوکس (بررسی اصالت با `SHA256SUMS.txt`).
2. برنامه را اجرا کرده روی **Configure Modem Login** (یا ⚙️) کلیک کنید ← آی‌پی مودم (`192.168.70.1`)، نام کاربری و رمز را وارد کنید ← **تست اتصال** ← **ذخیره**.
3. رمزها فقط محلی در `secrets.json` (دسترسی محدود به کاربر) ذخیره می‌شوند و درخواست‌های مودم همیشه مستقیم (`.no_proxy`) هستند.

> **نکات:** برای هشدار SmartScreen ویندوز روی **More info → Run anyway** کلیک کنید. اسکن همسایه‌های وای‌فای در ویندوز 11 نیازمند فعال بودن **Location Services** است.

## کلیدهای میانبر

`F5` / `Ctrl+R` بروزرسانی · `Ctrl+P` پینگ زنده · `Ctrl+M` تنظیم آنتن · `Ctrl+H` تاریخچه · `Esc` بستن پنجره

## سازگاری و ایمنی

- تست‌شده روی **Jointelly MT6890** (`JY_21H01_U1_v1.20`). فقط از API وب `ubus` استفاده می‌کند — بدون دستکاری فریمور یا NVRAM.
- فریمور متفاوتی دارید؟ یک [گزارش فریمور](.github/ISSUE_TEMPLATE/firmware-report.md) ثبت کنید.

## ساخت از سورس

نیازمند Rust، Node.js 22+ و `pnpm` (در لینوکس همچنین `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`).

</div>

```bash
pnpm install --frozen-lockfile && pnpm tauri build
```

<div dir="rtl">

## مجوز

[MIT](LICENSE)

</div>
