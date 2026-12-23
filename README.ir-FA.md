<div dir="rtl">

<div align="center">

<img src="./src-tauri/icons/icon.png" alt="Nira" width="120" />

# Nira

**یک پخش‌کننده‌ی چندرسانه‌ای مدرن و چندسکویی برای فیلم، سریال و هر چیز بین این دو.**

<p>
  🎬 HDR و Dolby Vision &nbsp;·&nbsp; 🎨 تم‌های استودیویی و شیدرها &nbsp;·&nbsp; 🌐 WebDAV / DLNA / SMB &nbsp;·&nbsp; 📱 کنترل از راه دور تحت وب
</p>

<p dir="ltr">
  <a href="https://github.com/Amirmkf/nira/releases"><img src="https://img.shields.io/badge/⬇%20Download%20Latest%20Release-6366f1?style=for-the-badge" alt="دانلود آخرین نسخه" /></a>
  <a href="https://github.com/Amirmkf/nira/issues"><img src="https://img.shields.io/badge/🐞%20Report%20a%20Bug-ef4444?style=for-the-badge" alt="گزارش باگ" /></a>
</p>

<p dir="ltr">
  <img src="https://img.shields.io/github/v/release/Amirmkf/nira?style=flat-square&label=Latest%20Release&color=6366f1" alt="آخرین نسخه" />
  <img src="https://img.shields.io/github/stars/Amirmkf/nira?style=flat-square&color=f59e0b" alt="ستاره‌ها" />
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux-0ea5e9?style=flat-square" alt="پلتفرم" />
  <img src="https://img.shields.io/badge/Built%20with-Tauri%20v2%20%2B%20Vue%203%20%2B%20mpv-orange?style=flat-square" alt="ساخته‌شده با Tauri، Vue و mpv" />
  <img src="https://img.shields.io/badge/License-GPL--3.0-green?style=flat-square" alt="مجوز" />
</p>

<p><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <strong>فارسی</strong></p>

</div>

<p align="center">
  <img src="docs/assets/screenshots/home-dock-dark.png" alt="پیش‌نمایش برنامه‌ی Nira" width="90%" />
</p>

> **Nira** یک پخش‌کننده‌ی چندرسانه‌ای مدرن و چندسکویی است که بر پایه‌ی **mpv**، **Tauri v2** و **Vue 3** ساخته شده است. این برنامه یک رابط کاربری دسکتاپ استودیویی و صیقل‌خورده را با رندر شتاب‌گرفته‌ی سخت‌افزاری HDR/Dolby Vision، کتابخانه‌های رسانه‌ی محلی و شبکه‌ای (بدون نمایه‌سازی پس‌زمینه)، کنترل از راه دور چنددستگاهی از طریق مرورگر و پخش زنده (Cast) ترکیب می‌کند.

<details dir="rtl">
  <summary dir="rtl"><strong>📑 فهرست مطالب</strong></summary>

- [ویژگی‌ها در یک نگاه](#features-at-a-glance)
- [ویژگی‌ها](#features)
- [تصاویر](#screenshots)
- [نصب](#installation)
- [میانبرهای صفحه‌کلید](#keyboard-shortcuts)
- [ذخیره‌سازی داده و امنیت](#data-storage--security)
- [نقشه‌ی راه](#roadmap)
- [توسعه](#development)
- [پرسش‌های متداول و رفع اشکال](#faq--troubleshooting)
- [مجوز](#license)
- [قدردانی](#acknowledgements)

</details>

---

<a id="features-at-a-glance"></a>
## ویژگی‌ها در یک نگاه

| دسته‌بندی | نکات برجسته |
| :--- | :--- |
| 🎬 **پخش** | HDR و Dolby Vision، ISO بلوری/DVD، شیدرهای GLSL، فایل `mpv.conf` سفارشی |
| 🎨 **سفارشی‌سازی** | تم‌های استودیویی، ۳ سبک نوار کناری، روشن / تیره / گرافیت، حالت فشرده |
| 🌐 **استریم** | SMB، WebDAV، DLNA، IPTV (‏M3U/M3U8)، پخش زنده روی DLNA و Chromecast |
| 📱 **کنترل از راه دور** | جفت‌سازی با کد QR، کنترلر وب چنددستگاهی، مرور شبکه |
| 🔊 **صدا و آنلاین** | استریم آنلاین با `yt-dlp`، پریست‌های صدا، زیرنویس دوگانه، حافظه‌ی ترک‌ها |

---

<a id="features"></a>
## ویژگی‌ها

### ۱. ویدیوی با کیفیت بالا، HDR و پخش دیسک

- رندر **HDR و Dolby Vision** روی macOS و Windows *(Dolby Vision در حال حاضر روی Linux پشتیبانی نمی‌شود).*
- **پشتیبانی از ISO بلوری و DVD**: یک تصویر `.iso` محلی را باز کنید یا درون برنامه بکشید و رها کنید، یا فایل `.iso` را مستقیم از طریق **SMB** یا **WebDAV** استریم کنید؛ Nira خودکار نوع دیسک را تشخیص می‌دهد و طولانی‌ترین عنوان را پخش می‌کند.
- **شیدرهای GLSL سفارشی**: یک یا چند زنجیره‌ی شیدر `.glsl` را در **حالت عمومی (General)** و **حالت انیمه (Anime)** پیکربندی کنید، با امکان روشن/خاموش کردن در هر پخش و تنظیم زنده‌ی رنگ (روشنایی، کنتراست، اشباع، گاما، رنگ‌مایه)، به‌علاوه‌ی زوم بدون اعوجاج و پریست‌های برش نسبت تصویر.
- **فایل `mpv.conf` سفارشی**: یک فایل `mpv.conf` بیرونی را مستقیم از **Settings ← Playback** بارگذاری کنید.

### ۲. فضای کاری ماژولار، تم‌ها و سبک‌های نوار کناری

- **مکان‌های کتابخانه‌ی رسانه**: پوشه‌های محلی، اشتراک‌های شبکه‌ای ذخیره‌شده یا مسیرهای سفارشی استریم/پلی‌لیست را در **Home** متصل کنید و هر زمان خواستید به‌صورت دستی اسکن کنید، بدون هیچ سربار نمایه‌سازی در پس‌زمینه.
- **تم‌های نوار کناری**: به‌راحتی بین **Docked Studio**، **Classic Floating** و **Compact Rail** از **Settings ← Appearance** یا با دکمه‌ی سریع نوار کناری جابه‌جا شوید.
- **ظاهر و بومی‌سازی**: یکی از تم‌های **System (Auto)**، **Light**، **Dark** یا **Graphite** را انتخاب کنید، **Compact Mode** را روشن یا خاموش کنید و بین **English** و **简体中文** جابه‌جا شوید.

### ۳. استریم و پخش زنده در شبکه‌ی شما

- **مرورگر شبکه**: مستقیماً از منابع **SMB / Samba**، **WebDAV** (با پین کردن گواهی HTTPS محلی و بافرینگ چندنخی اختیاری) و **HTTP DLNA** مرور و پخش کنید، با مرتب‌سازی بر اساس نام/تاریخ و مدیریت یکپارچه‌ی اتصال‌ها.
- **پخش زنده (DLNA و Chromecast)**: فایل‌های محلی، اشتراک‌های شبکه‌ای یا استریم‌های آنلاین را روی رندررهای رسانه‌ی DLNA و دستگاه‌های Chromecast پخش کنید، با پیشروی خودکار صف.

  > [!IMPORTANT]
  > هنگام Cast کردن، Nira را در حال اجرا نگه دارید — Nira جریان رسانه را بین منبع و گیرنده رله می‌کند.

- **IPTV و پلی‌لیست‌ها**: پلی‌لیست‌های **M3U / M3U8** را با تشخیص استریم زنده تجزیه کنید، پلی‌لیست‌های بومی بسازید و ترتیبشان را تغییر دهید و تاریخچه‌ی ادامه‌ی پخش را دنبال کنید.
- **نوار کناری پلی‌لیست زمینه‌محور**: وقتی چیزی در حال پخش است، نوار کناری به‌جای نمایش یک فهرست تخت، همراه آن عمل می‌کند. **Related** با یک تطبیق‌دهنده‌ی سریال/فصل/قسمت، قسمت‌های همسایه‌ی سریال فعلی را نشان می‌دهد، **Folder** فایل‌های کنار فایل فعلی را در منابع محلی، WebDAV، DLNA و SMB فهرست می‌کند، **Favorites** همه‌ی موارد ستاره‌دارشده را جمع می‌کند و **Playlists** پلی‌لیست‌های ذخیره‌شده و صف پخش را نگه می‌دارد.
- **علاقه‌مندی‌ها به‌عنوان تنها منبع حقیقت**: رسانه را از کارت‌های Home، نوار بالا، منوی راست‌کلیک پخش یا یک ردیف نوار کناری ستاره‌دار کنید. Nira ستاره را در پلی‌لیست حفاظت‌شده‌ی **Favorites** می‌نویسد، تصویر لحظه‌ای پلی‌لیست را دوباره می‌خواند و اگر پایگاه داده دیگر آن پلی‌لیست را نداشته باشد، هنگام راه‌اندازی دوباره آن را می‌سازد؛ بنابراین ستاره‌دار کردن دیگر بی‌صدا شکست نمی‌خورد.

### ۴. ویدیوی آنلاین (`yt-dlp`) و موتور صدا

- **استریم آنلاین پیشرفته**: یکپارچگی داخلی با `yt-dlp` که پلی‌لیست‌های YouTube را به‌صورت پلی‌لیست بومی پشتیبانی می‌کند، با **حداکثر رزولوشن استریم** قابل تنظیم (تا `4320p`)، **کدک ویدیوی ترجیحی** (`Auto`، `H.264`، `H.265`، `AV1`، `VP9`)، **کوکی‌های مرورگر** و مسیریابی از طریق پروکسی HTTP.
- **افکت‌های صدا و کنترل خروجی**: پخش را با پریست‌های **Movies**، **Music**، **Gaming** یا **Custom** (شامل Surround، Ambience، Clarity، Bass Boost و Dynamic Boost) تنظیم کنید، به‌صورت جداگانه برای هر رسانه یا سراسری *(نیازمند صدای PCM دیکدشده)*، به‌علاوه‌ی تعویض دستگاه خروجی صدا و پشتیبانی از passthrough.

### ۵. زیرنویس و ابزارهای پخش

- **زیرنویس دوگانه** برای تماشای دوزبانه، با موقعیت‌دهی مستقل و استایل قابل سفارشی‌سازی برای فونت، اندازه و رنگ.
- **تطبیق فازی زیرنویس و جست‌وجوی آنلاین**: فایل‌های زیرنویس هم‌نام را خودکار تطبیق می‌دهد و در **OpenSubtitles** (با پشتیبانی از `NIRA_OPENSUBTITLES_API_KEY`) و **SubSource** جست‌وجو می‌کند، با کش محلی نتایج.
- **حافظه‌ی ترک و تأخیر**: ترک‌های صدا و زیرنویس انتخاب‌شده را برای هر ویدیو (از جمله ترک‌های خارجی) به خاطر می‌سپارد و بازه‌های قابل تنظیم برای اسلایدر تأخیر صدا/زیرنویس ارائه می‌دهد.
- **جزئیات دسکتاپ**: تصویر در تصویر (**PiP**) روی macOS و Windows، بافرینگ هوشمند شبکه با نمایش لحظه‌ای سرعت، مدت زمان قابل تنظیم برای رد کردن معرفی (skip-intro) و نمایش تصویر، و **حالت والپیپر (Wallpaper Mode)** آزمایشی روی Windows.

### ۶. کنترلر راه دور تحت مرورگر

یک کد QR را در **Settings** یا از منوی راست‌کلیک پخش اسکن کنید تا یک گوشی، تبلت یا مرورگر دسکتاپ را از طریق شبکه‌ی محلی جفت کنید. چند کلاینت راه دور می‌توانند هم‌زمان یک نشست را کنترل کنند:

- پخش، مکث، جلو/عقب بردن، صدا، سرعت و پیمایش صف پلی‌لیست
- افزودن، مرور و پخش منابع شبکه‌ی **WebDAV / SMB / DLNA**
- تعویض ترک‌های صدا و زیرنویس و باز کردن URL مستقیم رسانه

#### زیر کاپوت

برنامه‌ی دسکتاپ و کنترلر وب دو کلاینت مستقل‌اند که با همان سرویس‌های هسته‌ی Rust کار می‌کنند. برای مرزهای کلاینت‌ها و بررسی قراردادها، [راهنمای معماری](docs/architecture.md) را ببینید.

پخش مستقیماً از طریق بایندینگ‌های Rust FFI خود Nira به **libmpv** بالادستی می‌رود — هیچ کتابخانه‌ی واسط یا ابزار بومی جداگانه‌ای برای ساخت لازم نیست — و ظاهر پنجره‌ی macOS، تصویر در تصویر، خروجی HDR و یکپارچگی Now Playing همگی کد AppKit درون‌ساخت هستند.

---

<a id="screenshots"></a>
## تصاویر

<p align="center">
  <strong>Home floating sidebar</strong><br>
  <img src="docs/assets/screenshots/home-floating-dark.png" alt="Web Remote Controller" width="90%" />
</p>

<p align="center">
  <strong>Home light mode</strong><br>
  <img src="docs/assets/screenshots/home-dock-light.png" alt="Web Remote Controller" width="90%" />
</p>

<p align="center">
  <strong>Video playback</strong><br>
  <img src="docs/assets/screenshots/video-playback.png" alt="Web Remote Controller" width="90%" />
</p>

<p align="center">
  <strong>کنترلر راه دور تحت وب</strong><br>
  <img src="docs/assets/screenshots/remote-controller.webp" alt="کنترلر راه دور تحت وب" width="90%" />
</p>

<p align="center">
  <strong>معماری بک‌اند مشترک</strong><br>
  <img src="docs/assets/diagrams/shared-backend.webp" alt="معماری بک‌اند مشترک" width="90%" />
</p>

---

<a id="installation"></a>
## نصب

نصب‌کننده‌ها و آرشیوهای پرتابل را از [صفحه‌ی Releases](https://github.com/Amirmkf/nira/releases) دانلود کنید.

| پلتفرم | نیازمندی | دانلود |
| :--- | :--- | :--- |
| 🍎 **macOS** | نسخه‌ی ۱۳ به بالا، Apple silicon و Intel | `.dmg` — فایل `Nira.app` را به Applications بکشید |
| 🪟 **Windows** | x64 و ARM64 | نصب‌کننده‌ی NSIS یا آرشیو Portable |
| 🐧 **Linux** | x64 و ARM64 | `.deb`، `.rpm` یا AppImage |

> [!NOTE]
> بیلدهای Linux نشست‌های **Wayland** را هدف گرفته‌اند (روی Ubuntu و Fedora Wayland تست شده)؛ نشست‌های خالص `X11` پشتیبانی نمی‌شوند.

### بسته‌های Linux (`.deb` / `.rpm`)

هر دو بسته کتابخانه‌های زمان‌اجرای مورد نیاز را اعلام می‌کنند، بنابراین مدیر بسته خودش آن‌ها را نصب می‌کند — با `apt`/`dnf` نصب کنید، نه با `dpkg -i`/`rpm -i` که تنها کمبودها را گزارش می‌کنند:

| بسته | وابستگی‌های اعلام‌شده |
| :--- | :--- |
| `.deb` | `libmpv2`، `libavformat60`، `libavcodec60`، `libavutil58`، `libswscale7` |
| `.rpm` | `mpv-libs`، `ffmpeg-libs` *(هر دو از RPM Fusion)* |

<div dir="ltr">

```bash
# Debian / Ubuntu — apt resolves the dependencies
sudo apt install ./Nira-*.deb

# Fedora — enable RPM Fusion first (mpv-libs and ffmpeg-libs live there), then install;
# --allowerasing replaces Fedora's ffmpeg-free libraries with the full ones
sudo dnf install \
  https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm \
  https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$(rpm -E %fedora).noarch.rpm
sudo dnf install --allowerasing ./Nira-*.rpm
```

</div>

> [!NOTE]
> نام وابستگی‌های فایل `.deb` همان sonameهای FFmpeg 6 و `libmpv2` هستند و روی Ubuntu 24.04+ و Debian 13 حل می‌شوند. روی توزیع‌هایی که هنوز FFmpeg 5 دارند (Ubuntu 22.04، Debian 12)، `apt` بسته‌هایی مانند `libavformat60` را قابل تأمین نمی‌داند — در آن صورت بسته را از سورس برای همان توزیع بسازید (بخش [توسعه](#development) را ببینید).

بسته‌های Homebrew cask و winget فقط برای Nira‌ی بالادستی منتشر می‌شوند، بنابراین این فورک از GitHub Releases استفاده می‌کند؛ برای ساخت بسته‌ها توسط خودتان از دستورهای بخش [توسعه](#development) استفاده کنید.

---

<a id="keyboard-shortcuts"></a>
## میانبرهای صفحه‌کلید

| ورودی | عملکرد |
| :--- | :--- |
| `Space` | پخش / مکث |
| `Left` / `Right` | جلو / عقب بردن *(گام در Settings قابل تنظیم است)* |
| `Up` / `Down` | افزایش / کاهش صدا به اندازه‌ی ۵٪ |
| `I` | روشن/خاموش کردن پوشش اطلاعات پخش |
| `Esc` | خروج از تمام‌صفحه |
| دوبار کلیک روی ویدیو | روشن/خاموش کردن تمام‌صفحه |
| کلیک وسط روی ویدیو | پنهان یا نمایان کردن کنترل‌های پخش *(هاور اشاره‌گر به مدت ۳ ثانیه سرکوب می‌ماند)* |

---

<a id="data-storage--security"></a>
## ذخیره‌سازی داده و امنیت

داده‌های برنامه در پوشه‌ی استاندارد داده‌ی محلی برنامه‌ی Tauri در سیستم‌عامل شما ذخیره می‌شوند:

| فایل | محتوا |
| :--- | :--- |
| `media.db` | پلی‌لیست‌ها، آیتم‌های پلی‌لیست، مکان‌های کتابخانه‌ی رسانه، تاریخچه‌ی پخش و فراداده‌ی نصب |
| `state.json` | وضعیت رابط کاربری، ترجیحات تم/نوار کناری، افکت‌های صدا و تنظیمات |
| `network_connections.json` | اتصال‌های ذخیره‌شده‌ی SMB، WebDAV و DLNA *(شامل گواهی‌های TLS برای سرورهای HTTPS پین‌شده)* |
| `thumbnails/` | تصاویر ثبت‌شده برای Now Playing و تاریخچه |

### معماری امنیتی

- **🔒 CSP سخت‌گیرانه و رندر ایمن**: Tauri یک Content Security Policy قفل‌شده اعمال می‌کند (`default-src 'self'`، `object-src 'none'`، `frame-ancestors 'none'`) و دارایی‌های پویا مانند کدهای QR کنترل از راه دور از تزریق HTML خام پرهیز می‌کنند.
- **🛡️ مرزهای بومی اعتبارسنجی‌شده**: دستورهای IPC در mpv پیش از رسیدن به پخش‌کننده اعتبارسنجی می‌شوند، عملیات DLNA و پلی‌لیست بر اساس حجم بایت محدود شده‌اند و بخش‌های مسیر مرورگری که می‌توانند از ریشه‌ی منبع خارج شوند رد می‌شوند.
- **🌐 سخت‌سازی شبکه و پروکسی**: اتصال‌های HTTPS در WebDAV از پین کردن گواهی برای رد تغییرات غیرمنتظره‌ی گواهی پشتیبانی می‌کنند، ثبت اتصال شبکه، نقاط پایانی فراداده‌ی ابری و طرح‌های (scheme) نامعتبر را مسدود می‌کند و کشف توضیحات دستگاه DLNA ریدایرکت‌های HTTP را دنبال نمی‌کند.
- **🔑 کلیدهای API و اعتبارنامه‌های محلی**: کلیدهای ارائه‌دهندگان زیرنویس آنلاین توسط کاربر ارائه می‌شوند یا از طریق `NIRA_OPENSUBTITLES_API_KEY` خوانده می‌شوند و در کد به‌صورت ثابت قرار داده نشده‌اند.

> [!WARNING]
> اعتبارنامه‌های اشتراک‌های شبکه‌ی ذخیره‌شده در `network_connections.json` به‌صورت متن ساده و محلی نگهداری می‌شوند — از اعتبارنامه‌های حساس محیط عملیاتی روی ماشین‌های مشترک استفاده نکنید.

---

<a id="roadmap"></a>
## نقشه‌ی راه و گام‌های بعدی

> این‌ها مواردی هستند که برای آینده برنامه‌ریزی شده یا در حال انجام‌اند. اولویت‌ها ممکن است تغییر کند — ایده‌ای دارید یا می‌خواهید کمک کنید؟ [یک Issue باز کنید](https://github.com/Amirmkf/nira/issues).

| # | مورد برنامه‌ریزی‌شده | توضیحات |
| :-- | :----------- | :---------- |
| ۱ | 🔊 **اکولایزر صدای بهبودیافته و بازطراحی حالت‌ها** | بازسازی موتور صدا با اکولایزری قدرتمندتر و سیستم حالت‌های بازطراحی‌شده (Movies / Music / Gaming / Custom) برای کنترل دقیق‌تر صدای پخش. |
| ۲ | 🎬 **Dolby Vision روی Linux** | آوردن پخش Dolby Vision به Linux — که فعلاً فقط روی macOS و Windows در دسترس است. |
| ۳ | 🖥️ **پشتیبانی از نشست X11** | پشتیبانی کامل از نشست‌های X11 در کنار Wayland. *(بیلدهای Linux در حال حاضر به Wayland نیاز دارند؛ بخش [نصب](#installation) را ببینید.)* |
| ۴ | 🎨 **تم‌ها و استایل‌های بیشتر** | تم‌ها و استایل‌های بصری بیشتر برای رابط کاربری — از جمله تم **Glass** و موارد دیگر — فراتر از Light / Dark / Graphite و سبک‌های فعلی نوار کناری. |
| ۵ | ✨ **چند شیدر با تعویض زنده** | پشتیبانی از چند شیدر GLSL همراه با گزینه‌ی تعویض زنده‌ی شیدر، مستقیم در حین پخش ویدیو. |
| ۶ | ⚙️ **پیکربندی گرافیکی mpv** | یک رابط گرافیکی برای مدیریت تنظیمات `mpv.conf` — دیگر نیازی به ویرایش دستی فایل‌های پیکربندی نیست. |
| ۷ | ⌨️ **پریست‌های میانبر به سبک پخش‌کننده‌های دیگر** | چیدمان میانبرهای صفحه‌کلید مشابه **VLC**، **KMPlayer** و **PotPlayer**، با گزینه‌ی سریع برای جابه‌جایی بین آن‌ها. |
| ۸ | 🧹 **بهینه‌سازی و پاکسازی کدبیس** | بهینه‌سازی مداوم عملکرد و پاکسازی کد در سراسر برنامه — پخش‌کننده‌ای سریع‌تر و سبک‌تر و کدبیسی که مشارکت در آن آسان‌تر است. |
| ۹ | 📱 **گزینه‌های بیشتر برای کنترلر راه دور تحت مرورگر** | گسترش کنترلر وب با کنترل‌ها و تنظیمات بیشتر فراتر از پخش/مکث، جلو/عقب بردن، صدا و تعویض ترک. |

> [!NOTE]
> Dolby Vision روی Linux و پشتیبانی از X11 پروژه‌های بزرگ‌تری هستند و به‌عنوان اهداف بلندمدت پیگیری می‌شوند. بقیه‌ی موارد ممکن است به‌تدریج و نسخه به نسخه عرضه شوند.

---

<a id="development"></a>
## توسعه

<details>
  <summary><strong>🚀 راه‌اندازی توسعه، پیش‌نیازها و مراحل بیلد</strong></summary>

### ۱. پیش‌نیازها

- **Node.js 22** و **pnpm** *(نسخه در `package.json` تثبیت شده است)* — نسخه‌ی تثبیت‌شده را با `corepack enable` فعال کنید
- زنجیره‌ابزار **Rust** پایدار (`rustup`)
- پوشه‌ی **`dist/`** هنگام اجرای مستقیم `cargo` (`mkdir -p dist`)؛ دستور `pnpm tauri dev` آن را می‌سازد
- وابستگی‌های ساخت Tauri v2 و کتابخانه‌های زمان‌اجرای mpv/FFmpeg — پیش از نخستین `pnpm tauri dev` بر اساس پلتفرم خود (پایین) نصبشان کنید

### ۲. آماده‌سازی پلتفرم (یک بار برای هر سیستم)

#### macOS (Apple silicon و Intel)

```bash
# Xcode command line tools و کتابخانه‌های upstream mpv/FFmpeg
xcode-select --install
brew install mpv ffmpeg pkg-config

# کپی dylibهای Homebrew و مانیفست MoltenVK ICD به src-tauri/libs،
# نرمال‌سازی install name و امضای ad-hoc
pnpm setup:libs
```

ساخت متقابل بسته‌ی Intel روی Apple silicon به target اضافی Rust نیاز دارد:

```bash
rustup target add x86_64-apple-darwin
MPV_TARGET_ARCH=x86_64 pnpm tauri build --target x86_64-apple-darwin --bundles app
```

#### Linux (Wayland)

Ubuntu / Debian — هدرهای توسعه به‌همراه ابزارهایی که `pnpm bundle:linux:release` برای ساخت `.deb`، `.rpm` و AppImage لازم دارد:

```bash
sudo apt update
sudo apt install -y \
    build-essential curl wget file \
    libssl-dev libglib2.0-dev libgtk-3-dev \
    libayatana-appindicator3-dev librsvg2-dev pkg-config \
    libwebkit2gtk-4.1-dev libmpv-dev \
    libavformat-dev libavcodec-dev libavutil-dev libswscale-dev \
    libsmbclient-dev patchelf rpm libfuse2t64 squashfs-tools \
    xdg-utils desktop-file-utils
```

در نسخه‌های قدیمی‌تر از Ubuntu 24.04 به‌جای `libfuse2t64` از `libfuse2` استفاده کنید.

Arch / CachyOS:

```bash
sudo pacman -S --needed base-devel pkgconf gtk3 webkit2gtk-4.1 librsvg \
    libayatana-appindicator mpv ffmpeg smbclient patchelf rpm fuse2 \
    squashfs-tools xdg-utils desktop-file-utils
```

Fedora:

```bash
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config gtk3-devel webkit2gtk4.1-devel \
    librsvg2-devel libappindicator-gtk3-devel mpv-libs-devel ffmpeg-free-devel \
    libsmbclient-devel patchelf rpm fuse squashfs-tools xdg-utils desktop-file-utils
```

سپس کتابخانه‌های زمان‌اجرا را بررسی کنید:

```bash
pnpm setup:libs
```

`pnpm setup:libs` از طریق `pkg-config` به‌دنبال `mpv`، `libavformat`، `libavcodec`، `libavutil` و `libswscale` می‌گردد و به کتابخانه‌های توزیع لینک می‌شود؛ `NIRA_USE_SYSTEM_MPV=1` مراحل کتابخانه‌ی همراه را صریحاً رد می‌کند.

#### Windows (x64 و ARM64)

- **Visual Studio C++ Build Tools** با workload *Desktop development with C++* (MSVC و Windows SDK) — برای `cargo` و ساخت کتابخانه‌های import مربوط به mpv لازم است
- **LLVM** (`winget install LLVM.LLVM`) *یا* همان `dumpbin.exe`/`lib.exe` موجود در MSVC
- **7-Zip** برای استخراج آرشیوهای دانلودشده‌ی mpv/FFmpeg
- رانتایم WebView2 (روی Windows 11 از پیش نصب است؛ روی Windows 10 نصب‌کننده‌ی NSIS آن را نصب می‌کند)

```powershell
pnpm install
pnpm setup:libs:win -- --arch x64     # روی میزبان ARM64 از --arch arm64 استفاده کنید
```

`pnpm setup:libs:win` بیلدهای `mpv-dev` و FFmpeg (GPL-shared) را دانلود و کتابخانه‌های import از نوع `.lib` را در `src-tauri/libs/mpv` می‌سازد. Tauri بار اول هنگام اجرای `pnpm bundle:win:release` خودش زنجیره‌ابزار NSIS را دانلود می‌کند.

#### ساخت متقابل بیلدهای Windows از Linux

بیلدهای MSVC برای x64 روی Arch Linux کار می‌کنند:

```bash
sudo pacman -S --needed clang lld llvm nsis unzip 7zip zip
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
pnpm setup:libs:win -- --target x86_64-pc-windows-msvc

pnpm check:win:cross     # cargo-xwin، ابزارهای llvm، makensis و کتابخانه‌های زمان‌اجرا را بررسی می‌کند
pnpm bundle:win:cross    # نصب‌کننده‌ی NSIS + نسخه‌ی پرتابل
```

مرحله‌ی ساخت آرشیو پرتابل به `zip`، `python3` یا `bsdtar` نیاز دارد.

### ۳. راه‌اندازی و اجرا

<div dir="ltr">

```bash
# Install JS dependencies
pnpm install

# Prepare/verify the mpv + FFmpeg runtime libraries for your platform
pnpm setup:libs          # macOS, Linux
pnpm setup:libs:win      # Windows

# Launch Nira in development mode (Vite on port 3000 + Tauri desktop shell)
pnpm tauri dev
```

</div>

برای پیش‌نمایش رابط کاربری در مرورگر بدون پخش بومی، `pnpm dev` را اجرا کنید و `/` را برای پوسته‌ی دسکتاپ یا `/remote.html` را برای کنترلر راه دور وب باز کنید.

متغیرهای محیطی اختیاری: `NIRA_OPENSUBTITLES_API_KEY` برای جست‌وجوی آنلاین زیرنویس، و `MPV_LOCAL_BUNDLE_DIR` / `MPV_RELEASE_ASSET_URL` برای ساخت با یک بسته‌ی mpv سفارشی به‌جای منبع پیش‌فرض.

### ۴. بررسی‌ها و بیلدها

<div dir="ltr">

```bash
# Run version checks, architecture/contract checks, and unit/regression tests
pnpm check:all

# Frontend regressions only (playback flow, sidebar theme, series matcher,
# favorites toggle planner, and security hardening)
pnpm check:frontend-regressions

# Typecheck and build both frontend entry points
pnpm build

# Production platform bundles
pnpm bundle:mac:release
pnpm bundle:linux:release
pnpm bundle:win:release

# Cross-compile Windows NSIS + portable builds from Linux
pnpm check:win:cross
pnpm bundle:win:cross
```

</div>

</details>

---

<a id="faq--troubleshooting"></a>
## پرسش‌های متداول و رفع اشکال

<details dir="rtl">
  <summary dir="rtl"><strong>macOS پیام «Nira is damaged and can't be opened» را نشان می‌دهد</strong></summary>

نسخه‌های آماده‌ی macOS هنوز با گواهی Apple Developer ID امضا نشده‌اند، بنابراین Gatekeeper ممکن است اولین اجرا را مسدود کند.

1. روی `Nira.app` راست‌کلیک کنید، **Open** را بزنید و در پنجره‌ی تأیید دوباره **Open** را انتخاب کنید.
2. یا در Terminal ویژگی قرنطینه را حذف کنید:

   <div dir="ltr">

   ```bash
   xattr -r -d com.apple.quarantine /Applications/Nira.app
   ```

   </div>

3. همچنین می‌توانید برنامه را از **System Settings ← Privacy & Security ← Open Anyway** مجاز کنید.

</details>

<details dir="rtl">
  <summary dir="rtl"><strong>وابستگی‌های ساخت در Linux و تفاوت <code>libmpv</code> سیستمی با کتابخانه‌های همراه برنامه</strong></summary>

بسته‌های توسعه‌ی لازم برای Ubuntu/Debian را نصب کنید:

<div dir="ltr">

```bash
sudo apt update
sudo apt install -y \
    build-essential curl wget file \
    libssl-dev libglib2.0-dev libgtk-3-dev \
    libayatana-appindicator3-dev librsvg2-dev pkg-config \
    libwebkit2gtk-4.1-dev libmpv-dev \
    libavformat-dev libavcodec-dev libavutil-dev libswscale-dev \
    libsmbclient-dev patchelf squashfs-tools xdg-utils desktop-file-utils
```

</div>

- وقتی بسته‌های توسعه‌ی `libmpv` و FFmpeg سیستمی نصب باشند (قابل تشخیص با `pkg-config`)، Nira روی Linux خودکار از آن‌ها استفاده می‌کند (`NIRA_USE_SYSTEM_MPV=1` مراحل کتابخانه‌های زمان‌اجرای همراه برنامه را رد می‌کند).
- کتابخانه‌های زمان‌اجرای همراه برنامه برای macOS و Windows بیلدهای اصلی upstream‌ی mpv هستند (`mpv` از Homebrew روی macOS و انتشارهای mpv-winbuild روی Windows)، بنابراین نیازی به ساخت فورک تغییریافته‌ی mpv یا کتابخانه‌ی بومی کمکی اضافه نیست.
- برای ساخت با یک پوشه‌ی `mpv` سفارشی یا همراه برنامه:

  <div dir="ltr">

  ```bash
  pnpm setup:libs /absolute/path/to/mpv-bundle
  ```

  </div>

- یا پیش از اجرای `pnpm setup:libs` مقدار `NIRA_MPV_LIB_DIR` / `MPV_RELEASE_ASSET_URL` را بازنویسی کنید.
- اگر اسکریپت بسته‌بندی Linux یا Windows خطای نبود runtime manifest داد، آن را روی پلتفرم مقصد دوباره بسازید:

  <div dir="ltr">

  ```bash
  pnpm sync:runtime:linux
  pnpm sync:runtime:win
  ```

  </div>

</details>

---

<a id="license"></a>
## مجوز

تحت **مجوز عمومی همگانی گنو نسخه‌ی ۳ فقط (`GPL-3.0-only`)** منتشر شده است. برای جزئیات، فایل [`LICENSE`](LICENSE) را ببینید.

---

<a id="acknowledgements"></a>
## قدردانی

تشکر ویژه از:

- **[FengZeng](https://github.com/FengZeng)** و پروژه‌ی [Soia](https://github.com/FengZeng/soia) برای موتور پخش‌کننده و معماری اصلی
- **[mpv](https://mpv.io)**، **[Tauri](https://tauri.app)**، **[Vue 3](https://vuejs.org)** و **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** برای نیرو بخشیدن به Nira

---

<div align="center">

**اگر Nira را دوست دارید، به آن در GitHub یک ⭐ بدهید!**

<p>
  <a href="https://github.com/Amirmkf/nira/releases">⬇️ دانلود</a> ·
  <a href="https://github.com/Amirmkf/nira/issues">🐞 گزارش باگ</a> ·
  <a href="https://github.com/Amirmkf/nira">⭐ ستاره در GitHub</a>
</p>

</div>

</div>
