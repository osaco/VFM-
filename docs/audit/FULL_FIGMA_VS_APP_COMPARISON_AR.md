# المقارنة الشاملة بين ملف فيجما (`VLC Redesign (Community).fig`) والتطبيق الفعلي (VFM)

> **تاريخ الفحص:** 2026-11-29  
> **ملف فيجما المرجعي:** `C:\Users\M.S.I\Downloads\VLC Redesign (Community).fig`  
> **حالة التطابق مع نسخة المشروع:** ملف فيجما في التنزيلات مطابق تمامًا لنسخة `design/source.fig` داخل المستودع (نفس بصمة SHA-256: `29B37C479EBB1CE05E5BFCE53DDF821D8CB42C2D736EE239FF71E3CA3C7B39D2`).

---

## 1. منهجية الفحص (كيف تمت المقارنة؟)

بعكس التقرير السابق (`docs/audit/FIGMA_COMPARISON.md`) الذي اعتمد على صور PNG المصدّرة فقط لعدم التمكن من فك ضغط `canvas.fig`، تم في هذا الفحص فك تشفير أرشيف `canvas.fig` بالكامل (مقطع الـ schema عبر `deflate` ومقطع البيانات عبر `zstandard` — إجمالي `7,496,099` بايت و`11,613` عقدة برمجية في مخطط Kiwi) إلى جانب مراجعة صور `design/*.png` وفحص جميع ملفات الواجهة (`crates/app/ui/*.slint`) وكود التنفيذ الفعلي (`crates/app/src/*.rs`, `crates/core/src/*.rs`, `crates/vlc-wrapper/src/*.rs`).

أظهر فك ملف `.fig` وجود **105 فريم وعنصر رئيسي في `Page 1`** (من بينها فريمات كاملة لم تُصدَّر كـ PNG في مجلد `design/`، مثل: `Onboarding` بـ 11 شاشة، `Player - customize` بـ 9 شاشات، `Player - Music`، `Add Subtitles to Playlist/Folder` بـ 4 شاشات، `Keyboard Shortcuts`، `Open network stream`، `new playlist`، `Profiles`، `Sorting Options` بـ 16 خيارًا، وقوائم السياق المختلفة).

---

## 2. الخلاصة التنفيذية (أين يقف التطبيق إجمالاً؟)

| المحور | التقييم الصريح | الملخص |
| :--- | :--- | :--- |
| **نواة التشغيل والهندسة** | قوي ومستقر | libVLC 3.0.x عبر إطارات داخل Slint (بلا مشاكل HWND airspace)، دعم كامل للعربية RTL، اختبارات وحدة وتكامل واسعة، سحب وإفلات متقدم، OpenSubtitles، وتقارير أعطال. |
| **شريط المشغّل السفلي والـ HUD** | متطابق جدًا | نفس الترتيب الهندسي، شريط البحث السميك `28px`، مخروط الصوت الأخضر، معاينات الوقوف، والاختفاء التلقائي. |
| **السايدبار الأيمن (الفلاتر والترجمة والصوت)** | متطابق جزئيًا + تعديلات مقصودة | الترجمة والـ EQ والقصّ والمرئيات تعمل حيًا، لكن مؤثرات الصوت المتقدمة (Compressor/Spatializer/Widener/Pitch) وبعض فلاتر الألوان (Cartoon/Gradient/Extraction) محذوفة بسبب قيود libVLC 3. |
| **المكتبة والشريط الجانبي** | مختلف هيكليًا + ناقص | فيجما يصمم شريط 7 أيقونات + سايدبار داخل المشغّل مع أقسام Home الستة وتصنيفات Music/Network/Playlists؛ التطبيق نقلها لنافذة مستقلة `LibraryWindow` بقوائم مسطحة وقسم `Playlists` فارغ. |
| **الإعدادات (`Settings`)** | متطابق شكليًا في التصنيفات، ناقص في البنود والربط | نفس الـ 13 فئة في 3 مجموعات، لكن التطبيق يعرض 52 إعدادًا فقط مقابل 110+ في فيجما، وحوالي 15 إعدادًا من المعروضة في التطبيق محفوظة في الملف دون أثر فعلي في التشغيل. |
| **التخصيص والترحيب ونوافذ السياق** | جزئي أو غير مطابق | التخصيص يطبّق آخر 4 أزرار فقط من أصل 20؛ الترحيب به عيب إخفاء أزرار Skip/Start على 125% DPI؛ نافذة إضافة الترجمة للمجلد/القائمة غير موجودة؛ و`Record` يلتقط صورة ثابتة فوق نفس الملف! |

---

## 3. مقارنة كل شاشة وفريم في فيجما مقابل التطبيق

### 3.1 شاشة المشغّل الرئيسية (`Player` — 7 فريمات + `Player - Light` + `Player - hide UI`)

**المتطابق:**
- شريط عنوان علوي (`40px`) وشريط تحكم سفلي (`54px`) يظهران مع حركة الفأرة ويختفيان بعد `2.5s` من السكون (`crates/app/ui/player.slint`).
- ترتيب شريط التحكم السفلي مطابق لـ `Player.png`: `Previous · Play (54×28 برتقالي) · Next · Elapsed · Seekbar (28px سميك) · Duration · Speaker · Volume Cone (أخضر #7BA213) · 4 أيقونات (Audio, Subtitles, Settings, Queue)`.
- التبديل بين الثيم الداكن والفاتح (`Player - Light`) والاتجاه العربي `RTL` (`Theme.rtl`).
- إخفاء الواجهة بالكامل (`Player - hide UI` عبر `hide_ui()`).
- سلوك الفأرة في المشغّل: نقر مفرد للتشغيل/الإيقاف، نقر مزدوج على الجوانب للقفز ±10 ثوانٍ وفي الوسط لملء الشاشة، عجلة الفأرة للصوت/التقديم، ونقر أوسط للكتم.

**غير المتطابق أو الناقص:**
1. **دمج المكتبة في نافذة المشغّل:** في 6 من أصل 7 فريمات `Player` في فيجما، شاشة المشغّل تتضمن يسارًا شريطًا جانبيًا من طبقتين (Rail من 7 أيقونات + لوحة تصفح المكتبة) مع شريط علوي يحوي `⋯` (قائمة التطبيق) وزر طي السايدبار ومسار المجلد وزر `↗`. في التطبيق، `PlayerWindow` لا يحتوي سايدبار المكتبة إطلاقًا، وزر العلامة في الشريط العلوي يفتح نافذة الإعدادات مباشرة بدل القائمة الرئيسية.
2. **قائمة التطبيق الموحدة (`menu` 6062:13354 و`Profiles` 6648:20666):** فيجما يضم قائمة منسدلة من الأعلى تحتوي: `Open File(s)`, `Open Folder`, `Open Network Stream`, `Open Disc`, `Open Capture Device`, `Convert`, `Open Recent`, `Profile (Movies/Shows/Music/Work/New)`, `Keyboard Shortcuts`, `Customize Player`, `Settings`, `About VLC`. **هذه القائمة العلوية غير موجودة في `PlayerWindow`**.
3. **التبديل على نص المدة (`Duration` / `-Remaining`):** في فيجما، النقر على الوقت الإجمالي `00:25:40` يبدله إلى المتبقي `-00:23:30`. في `player.slint:878` الوقت يعرض `root.duration` فقط ولا يستجيب للنقر.
4. **محتوى نافذة الـ Queue (`Controls` 491:1780):** فيجما يضم في البوبوفر 3 تبويبات: `Queue | Bookmarks | Chapters`. التطبيق يعرض قائمة الانتظار فقط في `QueuePanel` (`library.slint`) ونقل الفصول والعلامات إلى تبويب `Playback` داخل `RightSidebar`.
5. **الخط الزمني للترجمة على شريط التمرير (`sub timeline` 3744:12361):** غير مرسوم على `VfmSeekBar` رغم وجود مفتاح التشغيل `subtitle.timeline` في الكود.
6. **وضع السمة واللون (Branding):** فيجما يستخدم اسم `VLC Media Player` وأيقونة المخروط؛ التطبيق يستبدلها عمدًا بـ `VFM` وفق قاعدة المشروع (`CLAUDE.md`).

---

### 3.2 قائمة النقر باليمين (`right-click menu` — فريم 6065:13616)

**المتطابق:**
- تحتوي قائمة السياق في `player.slint:210-238` على نفس الـ 15 عنصرًا تقريبًا مع أيقونات واختصارات: `Play (Space)`, `Stop (S)`, `Previous Item (P)`, `Next Item (N)`, `Record (R)`, `Hide UI (Ctrl+\)`, `Playback`, `Video`, `Audio`, `Subtitles`, `More Settings`, `Playlist`, `Open Media`, `Customize`, `Quit`.

**غير المتطابق أو المعطل:**
1. **`Record (R)` لا يسجل فيديو:** في `crates/app/src/main.rs:1591` الدالة `ui.on_record` تنفذ `p.snapshot(&data_dir.join("snapshot.png"))` — أي أنها تلتقط **صورة ثابتة** وتستبدل نفس الملف `snapshot.png` كل مرة، ولا يوجد تسجيل فيديو/صوت فعلي.
2. **`Playback` في قائمة السياق لا يفعل شيئًا حقيقيًا:** في `player.slint:380` يكتفي بإظهار رسالة OSD نصية بكلمة `"Playback"` (`root.show-osd("", Strings.s_menu_playback)`) ولا يفتح قائمة فرعية ولا تبويب `Playback` في الشريط الجانبي.
3. **غياب القوائم الفرعية المتداخلة:** فيجما يظهر أسهم `>` لفتح قوائم فرعية مباشرة لكل من `Playback`, `Video`, `Audio`, `Subtitle`, `More Settings`, `Playlist`, `Open Media`؛ التطبيق يكتفي بفتح البوبوفر أو السايدبار أو نافذة مستقلة.

---

### 3.3 وضع الموسيقى (`Player - Music`) والمشغّل المصغّر (`Miniplayer`)

**المتطابق:**
- وجود وضع مخصص للموسيقى في `player.slint:499-558` (`music-mode`) عند تشغيل ملفات صوتية فقط، مع عرض العنوان والفنان وبطاقة مركزية، وظهور رسم الموجة الصوتية (`waveform-peaks` عبر `symphonia`) خلف شريط التمرير.
- وجود نافذة صورة داخل صورة (`PipWindow` في `crates/app/ui/pip.slint`).

**الناقص وغير المتطابق:**
1. **أغلفة الألبومات المضمنة (Embedded Album Art):** التطبيق لا يستخرج صورة الغلاف من الملفات الصوتية (تم تأكيد ذلك في `PHASES.md` وغياب أي مستخرج صور أغلفة)، ويعرض بدلًا منها بطاقة لونية ثابتة بـ 3 خطوط أفقية.
2. **الميني بلاير (`Miniplayer` 970:3091):** في فيجما (`391×339` ويتوسع إلى `391×690`) يحتوي المشغّل المصغّر على غلاف/فيديو، أزرار تشغيل/سابق/تالي/ملء شاشة، وقائمة انتظار `Queue` مدمجة بداخله (`4 items - 2h 3m`). في التطبيق، `PipWindow` (`360×220`) يعرض الفيديو والعنوان وزر الإغلاق وشريط تقدم نحيف فقط بدون أزرار تحكم ظاهرة وبدون قائمة انتظار.

---

### 3.4 الشريط الجانبي الأيمن (`RightSidebar` مقابل `Subtitles.png`، `Controls`، `Property 1=expanded*.png`)

**الهيكل العام:**
- فيجما: 4 تبويبات (`Playback | Video | Audio | Subtitles`) + قائمة `Presets` منسدلة مثبتة أسفل التبويب + زر `Open Advanced Settings`.
- التطبيق (`crates/app/ui/sidebar.slint`): 5 تبويبات (`Subtitles | Audio | Video | Playback | Presets`).

**تبويب الترجمة (`Subtitles`):**
- **الموجود ويعمل:** اختيار المسار المضمن، اللغة المفضلة، صيغة الترجمة، Delay، Speed، Duration Factor، الخط (Auto / Inter / Noto Sans Arabic)، لون النص ولون الحد (8 ألوان جاهزة)، الحجم (Relative/Pixels)، الموضع العمودي، سمك الحد، تحميل ترجمة خارجية، والبحث في OpenSubtitles.
- **الناقص:**
  - `Embedded Sub Format` toggle (غير موجود كعنصر مستقل في التبويب).
  - `Text Opacity`، `Bold`، `Shadow` (اللون + المسافة + الزاوية)، `Background` (اللون + الشفافية `Background Opacity`).
  - إدخال لون Hex مخصص (في فيجما يوجد مربع نص `#B8B8B8` + مربع معاينة اللون؛ في التطبيق 8 دوائر ثابتة فقط).
  - السحب التفاعلي على خط زمني للترجمة (`Subtitle Timeline` لمزامنة السطور بصريًا).
- **خلل برمجي فعلي مكتشف:** في `crates/app/ui/player.slint:603` النص الأمامي للترجمة مضبوط على `font-family: Theme.font;` بدل `root.subtitle-font-family;` (بينما طبقات الحد الأربع تستخدم `root.subtitle-font-family`!) — أي أن تغيير خط الترجمة في السايدبار يغيّر خط الـ Outline ولا يغيّر خط النص الداخلي.

**تبويب الصوت (`Audio`):**
- **الموجود ويعمل:** `Audio Delay`، اختيار جهاز الإخراج (`Output Device`)، وموازن الصوت `Equalizer` (Preamp + 10 نطاقات حيّة عبر libVLC + 5 قوالب: Flat, Bass boost, Treble boost, Vocal, Night).
- **المفقود (مقارنة بفيجما):**
  - `Audio Language` & `Stereo Mode` في التبويب.
  - عدد القوالب وترددات EQ: فيجما يعرض 18 قالبًا (`None, Flat, Classical, Club, Dance, Full base, ...`) وترددات `60Hz..16kHz`؛ التطبيق يعرض 5 قوالب فقط في الـ Sidebar وترددات libVLC `31Hz..16kHz`.
  - **`2 Pass` toggle** للـ Equalizer.
  - **`Compressor`** (FM5/Peak, Attack, Release, Threshold, Ratio, Knee Radius, Makeup Gain).
  - **`Spatializer`** (Size, Width, Wet, Dry, Damp).
  - **`Stereo Widener`** (Delay Time, Feedback Gain, Crossfeed, Dry Mix).
  - **`Adjust Pitch`** (semitones).
  - *(ملاحظة تقنية: كما يوضح `docs/audit/SIDEBAR_ADVANCED_PLAN.md`، أُزيلت فلاتر Compressor/Spatializer/Widener من الواجهة لأن libVLC 3 لا يمرر `:audio-filter` لسلسلة الإخراج في هذا البناء).*

**تبويب الفيديو (`Video`):**
- **الموجود ويعمل حيًا:** معاينة مصغرة + 5 تعديلات ألوان (`Brightness, Contrast, Saturation, Hue, Gamma`) + `Zoom` + `Aspect Ratio` + `Rotation (0/90/180/270)` + `Flip H/V` + قسم `Crop & Look` (`Crop Top/Bottom/Left/Right`, `Sharpen`, `Posterize`, `Sepia`, `Film Grain`) مطبّقة مباشرة على الإطارات عبر `crates/core/src/look.rs`.
- **المفقود (مقارنة بفيجما):**
  - `HDR` (`Auto, Off, HDR10, HDR10+, Dolby Vision, HLG`).
  - `Resolution` (`Best Available`) و`Render` (`Local`).
  - أزرار القفل/الربط (`Link`) لـ `Top/Bottom` و`Left/Right` في القصّ.
  - `Banding Removal Radius` داخل `Essential`.
  - قسم `Colors` بالكامل تقريبًا: `Color Extraction (#FF0000)`, `Color Threshold` (Saturation/Similarity), `Negate Colors`, `Gradient` (+ قائمة التدرجات), `Color`, `Cartoon`.
  - أقسام `Geometry`, `Overlay`, `Advanced` القابلة للطي في فيجما.
  - حفظ إعدادات `Crop & Look` ضمن `PresetPayload` (حاليًا `snapshot_payload` في `presets_ui.rs` لا يحفظها).

**تبويب التشغيل (`Playback`) والـ `Presets`:**
- **الموجود ويعمل:** `Speed`، `Waveform` toggle، `Metadata` panel، قائمة `Chapters`، قائمة `Bookmarks` مع الإضافة والحذف.
- **المعطّل / الشكلي أو المفقود:**
  - **`Sleep Timer` (`playback.sleep`):** في `main.rs:1898` يحفظ منزلق الدقائق القيمة كنص (`30 min`) فقط — **لا يوجد أي مؤقت عد تنازلي في التطبيق يوقف أو يغلق التشغيل**!
  - **`Show Subtitle Timeline on Seekbar` (`subtitle.timeline`):** التبديل يحفظ الحالة فقط ولا يظهر على شريط البحث.
  - **`Show Statistics`:** غير موجود في التبويب (إحصائيات الإطارات موجودة في `--bench` عبر سطر الأوامر فقط).
  - **`Reverse`:** غير مدعوم (لا يدعمه libVLC).
  - **`Audio Visualizer`:** غير موجود (`Disabled / Spectrometer / Scope / Spectrum / Waveform`).
  - **مؤشرات A-B Loop (`00:01:50* | 00:02:40*`):** غير موجودة داخل التبويب (الميزة تعمل بالاختصار فقط).
  - **إعادة تسمية Bookmark:** الدالة موجودة في `core/src/bookmarks.rs` لكن لا يوجد زر أو حقل لإعادة التسمية في `sidebar.slint`.

---

### 3.5 المكتبة وتصفح الوسائط (`LibraryWindow` مقابل `Player.png`, `Player-1.png`, `sidebar`)

هذه هي أكثر منطقة تختلف فيها البنية عن فيجما:
1. **غياب الشريط المزدوج (7-icon Rail + Panel):** فيجما يضع شريطًا رأسيًا رفيعًا بـ 7 أيقونات (`Home, Videos, Music, Network, Playlists, Recent, +`) مع قائمة قابلة للطي؛ التطبيق يستخدم نافذة مستقلة بشريط واحد من 8 أزرار نصية (`Home, Videos, Music, Network, Playlists, Recent, Pinned, Folders`).
2. **صفحة `Home`:** فيجما يقسمها إلى 6 أقسام غنية (`Continue Watching`, `Listen Again`, `Frequently Visited Folders`, `Frequently Visited Playlists`, `Frequently Listened Artists`, `Latest Streams`). التطبيق يعرض قائمة واحدة مسطحة لأحدث 24 ملفًا.
3. **قسم `Music`:** فيجما يتيح تصفح `Songs`, `Albums`, `Artists`, `Genres` ببطاقات فنانين وأغلفة؛ التطبيق يعرض الملفات الصوتية كقائمة ملفات خام بلا وسوم ID3/FLAC (`lofty` مذكورة في `PHASES.md` لكنها غير مضافة للمشروع).
4. **قسم `Network`:** فيجما يضم `Add Network Stream`, `Podcasts`, `Radio`. التطبيق يتيح إضافة رابط بث أو M3U فقط ولا يوجد `Podcasts` أو `Radio`.
5. **قسم `Playlists` ونافذة `New Playlist` (`6259:14954`):**
   - في `crates/app/src/library_ui.rs:230`: `Section::Playlists => Vec::new(), // populated on demand when a playlist is opened` — **قسم قوائم التشغيل في الواجهة يعرض فراغًا دائمًا ولا توجد واجهة لإنشاء/عرض/تعديل قوائم التشغيل** رغم وجود جداولها في `store.rs`!
   - نافذة `New Playlist` في فيجما (تسمية + صورة + سحب ملفات) غير موجودة.
6. **خيارات الترتيب (`Sorting Options` 856:2215):** فيجما يعرض **16 خيارًا** (تشمل Artist, Album, Track Number, URI, Disc Number, Unwatched/Watched, Newest/Oldest, Title A-Z/Z-A). التطبيق يعرض في `LibraryWindow` **3 خيارات فقط** في القائمة المنسدلة (رغم وجود 10 خيارات في `core::library::SortMode`).
7. **قوائم السياق في المكتبة (`file / folder / playlist context menu`):** غير موجودة في التطبيق! لا يوجد كليك يمين على ملف أو مجلد في المكتبة لـ: `Mark as Watched`, `Favorite`, `Stream`, `Convert`, `Show in File Explorer`, `Go to Source`, `Add Subtitle/Audio Tracks`, `Properties & Metadata`, `Resync`, `Export Playlist`. (المتاح فقط زر Add to queue وزر Pin لكل صف).
8. **شريط المسار (`Breadcrumb`):** في التطبيق نص ثابت، بينما في فيجما تفاعلي للتنقل الهرمي داخل المجلدات (`Videos / Shows / The Wand / S01`).
9. **تبديل `ViewMode`:** في `library.slint` توجد 3 أزرار (`Grid, List, Detail`)، لكن زر `Detail` يعرض نفس صفوف `List` مع سطر `subtitle` إضافي فقط، ولا توجد بطاقات تصفح مجلدات فعلية مثل `Player-1.png`.

---

### 3.6 نافذة الإعدادات (`SettingsWindow` مقابل 13 فريم `Settings - *`)

**المتطابق:**
- 13 تصنيفًا مطابقة في الاسم والترتيب ومجمّعة تحت `App (4) · Media (5) · System (4)`.
- البحث الفوري عبر التصنيفات، زر إظهار/إخفاء `Advanced Options`، أيقونة `i` للشرح، عدّادات التعديلات، وإعادة التعيين.

**الفجوات بين الإعدادات المعروضة في التطبيق وتصميم فيجما (52 إعدادًا في التطبيق مقابل 110+ في فيجما):**
- **أبرز البنود المفقودة من الإعدادات في كل تصنيف:**
  - **General:** `Show confirmation and error dialogs`, `Check for updates automatically`, `Developer mode`, `Save a log / Log file / Log details / Log format / System log`, `Additional command line options`, `Collect playback statistics`, `Open configurations folder`, وألوان التمييز 8 بدل 9 (ينقص الأصفر الزيتوني والرمادي).
  - **Interface:** `Custom skin`, `Resize window to fit video`, `Keep window above other windows`, `Show window decorations`, `Show filename in title bar`, `Open fullscreen on (screen)`, `Start in compact mode`, `Auto-hide delay`, `System tray icon / Start minimized / Track change popup`, `Show playlist as tree`, `Window opacity`, `Pause when minimized`, `Bring to front`, `Show cover art`, `Fullscreen controls opacity/sensitivity`.
  - **Privacy:** `Never remember items matching`, `Clear history now` (زر فوري), `Fetch titles/cover art from internet`, `Last.fm scrobbling (username + URL)`.
  - **Controls:** أزرار `Very short / Short / Medium / Long skip` الأربعة (في التطبيق شريط واحد `SeekStepMs`), `Horizontal scroll`, `Reverse scroll direction`, `Web remote control + Port`.
  - **Playback:** `Pause when another app uses audio`, `Preferred video quality`, `Preferred menu language`, `Default audio/subtitle track`, `Stop after each item`, `When playback finishes`, `Seek precisely`, `Show thumbnail while scrubbing` (كإعداد مستقل), `Default optical drive`, `Repair damaged AVI`, `Load matching .mkv files`, `Time-shift buffer`.
  - **Video:** `Enable video`, `Start in fullscreen`, `Stop screensaver`, `Play video as desktop wallpaper`, `Reset picture`, `Deinterlacing Method`, `Crop`, `Scale / Position in window`, `Show preview after capture`, `Custom aspect/crop ratios`, `Monitor pixel aspect ratio`.
  - **Audio:** `Enable audio`, `Output device`, `Speaker setup`, `Maximum volume 200%/300%`, `Startup volume mode`, `Normalize loudness / Target level / Night mode / Replay gain`, `Equalizer inline`, `Two-pass / Spatial / Widener / Compressor / Pitch / Chorus / Karaoke`, `Visualizer`, `Pass compressed audio / Dolby Surround / Resampling quality`.
  - **Subtitles:** `Enable subtitles`, `File name matching mode`, `Font / Size values (Relative/Pixels) / Bold / Text color + opacity / Outline color / Shadow / Background / Vertical position choice / Subtitle delay slider`, `OSD feedback duration / Show filename duration`, `Load subtitles from folders / Ignore ASS styling / Text direction / Monospace font`.
  - **Library:** `Apply to files from file manager`, `Add instead of replacing`, `Include subfolders`, `Show hidden files`, `Fetch titles & artwork`, `Use the media library`.
  - **Network:** تصنيفات `Buffering` المتعددة (Local/Discs/Network/Live), `HTTP proxy + password`, `Verify certificates`, `Cipher preference`.
  - **Performance:** `Video post-processing`, `Decoding threads`, `Drop frames`, `Real-time priority / Process priority`, `Rescan plugins`, `Encoder / Decoder / Clock sync / Jitter`.
  - **Recording:** `Save recordings to`, `Record without re-encoding`, `Discover cast devices / Cast quality`, `Play locally while streaming`, `Include audio/video/subtitles`, `Encoding preset / Tuning`.
  - **Extensions:** `Find more extensions`, `Add / Remove`, `Load add-ons on startup`.

**⚠️ إعدادات موجودة في واجهة التطبيق وتحفظ في `settings.toml` لكنها غير موصولة بأي سلوك فعلي في `main.rs` / `vlc-wrapper`:**
1. `recording.snapshot-folder`, `recording.snapshot-format`, `recording.snapshot-prefix`: غير مستخدمة إطلاقًا (اللقطة تُحفظ دائمًا في `data_dir/snapshot.png`).
2. `video.deinterlace`, `video.hardware-decoding`: غير ممرّرتين لـ libVLC.
3. `audio.prefer-original`, `audio.mute-on-start`: غير مطبّقتين عند التشغيل/الإقلاع.
4. `playback.default-speed`, `playback.auto-advance`: غير مستخدمتين في دورة التشغيل.
5. `network.timeout`, `network.caching`, `performance.skip-loop-filter`: لا تُمرر لـ `Instance` أو `Media`.
6. `privacy.remember-recent`, `privacy.clear-recent-on-exit`: لا تمنع الحفظ ولا تمسح السجل عند الإغلاق.
7. `extensions.folder`: مسار فقط بلا محمل إضافات.
8. `subtitles.search-language`, `library.scan-on-start`, `library.sort`: غير موصولة تلقائيًا عند الإقلاع/البحث.

---

### 3.7 نافذة اختصارات لوحة المفاتيح (`Keyboard Shortcuts` 2437:14832)

- **المتطابق:** نافذة مخصصة من داخل الإعدادات (`settings.slint`) تدعم البحث الفوري، التجميع حسب الفئات، النقر لإعادة التعيين، كشف التعارضات، وإعادة الضبط والاستيراد/التصدير (`hotkeys.toml`).
- **الناقص:**
  1. **عمود `Global Hotkey`** (اختصارات النظام الشاملة عندما تكون النافذة غير نشطة) غير موجود.
  2. **قائمة التصفية `All Fields`** بجانب حقل البحث غير موجودة.
  3. أزرار `Cancel / Save` الصريحة (الحفظ فوري في التطبيق).

---

### 3.8 نافذة إضافة الترجمات (`Add Subtitles to Playlist/Folder` — 4 فريمات)

- **الحالة:** **غير موجودة تمامًا في التطبيق**.
- فيجما يصمم نافذة متكاملة (`1048×800`) تتيح اختيار الهدف (`To This Folder / To This File / To This Playlist`) والمصدر (`From Computer / From OpenSubtitles / From Link ...`) ثم ربط كل حلقة بملف الترجمة الموافق لها في جدول ثنائي العمود وحفظها دفعة واحدة. في التطبيق يوجد فقط منتقي ملفات للملف الحالي + نافذة بحث OpenSubtitles منفصلة.

---

### 3.9 نافذة الترحيب الأولى (`Onboarding` — 11 فريمًا)

- **المتطابق:** اختيار الثيم (`System / Dark / Light`)، اختيار لون التمييز (`Accent`)، وملخص الاختصارات الأساسية.
- **الفجوات والمشاكل:**
  1. فيجما مقسم إلى **3 خطوات** (`1. الترحيب + اختيار مجلد الوسائط ~/Videos`, `2. الثيم واللون مع معاينة حية للمشغل`, `3. الاختصارات`) مع أزرار `Back / Next / Finish`. التطبيق يعرضها كلها في شاشة واحدة دون خطوة اختيار مجلد الوسائط ودون معاينة المشغل.
  2. **خلل مؤكد (`crates/app/ui/onboarding.slint` + `docs/audit/UI_AUDIT.md`):** على مقياس شاشة 125% DPI، صف أزرار `Skip / Start` يخرج أسفل حدود النافذة ولا يُرسم، كما أن `FocusScope` الخاص بلوحة المفاتيح مُعلّق في السطر 214 (`// TEMP EXPERIMENT: scope removed`).

---

### 3.10 نوافذ فتح الوسائط والتحويل والبث (`OpenMediaWindow` مقابل `Open network stream`)

- **تفوّق التطبيق:** بنى التطبيق نافذة موحدة بـ 8 أوضاع متصلة بـ libVLC وDirectShow (`File`, `Folder`, `Network`, `Capture`, `Clipboard`, `Recent`, `Convert`, `Stream`).
- **الناقص مقارنة بفيجما:**
  1. **`Open Disc (Ctrl+D)`:** غير موجود تمامًا في نافذة فتح الوسائط ولا في الواجهة.
  2. **`Open Network Stream` المتعدد:** فيجما يتيح إدخال **عدة روابط** مع حقل **`Playlist Name (optional)`** لحفظها فورًا كقائمة تشغيل؛ التطبيق يقبل رابطًا واحدًا في حقل `OpenMediaWindow`.

---

### 3.11 تخصيص الشريط والملفات الشخصية (`CustomizeWindow` مقابل `Player - customize` و`Profiles`)

- **المتطابق:** وجود نموذج `Layout` بـ 3 مناطق (`Leading, Centre, Trailing`) و`Profile` بصيغة JSON، مع نافذة `CustomizeWindow` (`customize.slint`) للحفظ والتصدير والاستيراد وإعادة الضبط.
- **الفجوات الجوهرية:**
  1. **16 من أصل 20 عنصرًا للعرض فقط:** في `player.slint` يطبق الشريط الفعلي ترتيب/وجود الـ 4 أزرار الأخيرة فقط (`Audio, Subtitles, Settings, Playlist`)؛ أما `Stop, Repeat, Shuffle, Speed, Chapters, Snapshot, PiP, Fullscreen, Waveform, ...` فلا تُرسم ديناميكيًا على شريط المشغّل مهما غيّرتها في نافذة التخصيص!
  2. **غياب السحب والإفلات في التخصيص:** التخصيص يتم بالنقر وأسهم `↑ / ↓` في قائمة جانبية، وليس سحبًا وإفلاتًا مباشرًا فوق شريط المشغّل كما في `Player - customize` (التي تضم أيضًا 30 عنصرًا تشمل `Spacer`, `Divider`, `Forward/Backward 10s/15s`, `HDR`, `Favorite`, `Bookmark`, `Properties`, `Replay`, `Thumbnail`, `Artist/Folder/Playlist Name`).
  3. **البروفايلات لا تحفظ الإعدادات:** `Profile.settings` موجود في البنية (`crates/core/src/layout.rs:276`) لكنه فارغ دائمًا، ولا توجد قائمة تبديل البروفايلات (`Movies / Shows / Music / Work / New`) من المشغّل.

---

## 4. حصر المزايا الإضافية في التطبيق (غير ظاهرة في فيجما أو متفوقة عليه)

بالمقابل، يحتوي التطبيق على قدرات حقيقية غير موثقة كتصميم بصري في فيجما أو منفذة بشكل أعمق:
1. **دعم العربية وRTL كامل** في كل النوافذ والاختصارات وتنسيق النصوص، مع كشف ترميز `Windows-1256` تلقائيًا للترجمات العربية.
2. **السحب والإفلات الذكي (`crates/core/src/drop.rs`):** تفريق الفيديو/الصوت/الترجمة/الروابط/قوائم `M3U/PLS`، الاقتران التلقائي لملف فيديو + ترجمة، وحفظ ترجمة معلقة قبل فتح الفيديو.
3. **معاينة الوقوف على شريط التمرير (`SeekGrabber`):** قارئ إطارات headless منفصل بذاكرة كاش لا يعطل التشغيل الرئيسي.
4. **مرئيات `VideoLook` على مستوى الإطارات:** قصّ حي + حدة + Posterize + Sepia + Film Grain.
5. **تكامل Windows:** أزرار الوسائط وSMTC، السجل التلقائي للأعطال (`crash.log`)، تسجيل ارتباطات الملفات (`--associate`)، واختبارات الأداء (`--bench`).
6. **قيود الأداء الموثقة:** مسار الإطارات على CPU يعمل بنحو ~36 fps لـ 1080p60 RGBA و~9 fps لـ 4K30 (مسار GPU NV12 + wgpu غير منفذ بعد).

---

## 5. الاستنتاج النهائي وخارطة الإكمال المقترحة

التطبيق حاليًا في مرحلة **"إصدار عملي قابل للاستخدام الأساسي"** وليس **"مطابقًا 100% لملف فيجما"**. الفجوة ليست في نواة التشغيل (libVLC + Slint)، بل في 3 مسارات واضحة:

### المسار الأول — إصلاحات حرجة وفجوات خادعة للمستخدم (الأعلى أولوية)
1. **إصلاح `Onboarding`:** استعادة `FocusScope` وإصلاح ظهور أزرار `Skip / Start` على 125%+ DPI.
2. **فصل `Snapshot` عن `Record`:** ربط اللقطة بإعدادات `snapshot_folder / snapshot_format / snapshot_prefix` مع ترقيم تسلسلي بدل الكتابة فوق `snapshot.png`، وإما تنفيذ التسجيل الفعلي أو تسمية الزر `Snapshot` بوضوح.
3. **إصلاح خط الترجمة الرئيسي في `player.slint:603`:** استخدام `root.subtitle-font-family` بدل `Theme.font`.
4. **تفعيل `Sleep Timer` فعليًا:** إضافة مؤقت عد تنازلي في `main.rs` يوقف التشغيل عند انتهاء الدقائق المحددة.
5. **ربط زر `Playback` في قائمة السياق:** فتح تبويب `Playback` في الشريط الجانبي بدل الاكتفاء برسالة OSD.
6. **تفعيل قسم `Playlists` في المكتبة** (بدل إرجاع قائمة فارغة) وإتاحة إنشاء/فتح قوائم التشغيل.

### المسار الثاني — تفعيل الوعود الموجودة في الواجهة الحالية
1. جعل شريط المشغّل السفلي ديناميكيًا بالكامل ليطبق كل الـ 20 عنصرًا من `CustomizeWindow` وليس آخر 4 أزرار فقط.
2. ربط الإعدادات غير المفعّلة (`hardware_decoding`, `deinterlace`, `network_caching`, `skip_loop_filter`, `default_speed`, `auto_advance`, `mute_on_start`, `prefer_original_audio`, `clear_recent_on_exit`) أو إخفاء ما لا يُدعم بوضوح.
3. رسم **الخط الزمني للترجمة** على شريط البحث عند تفعيل `subtitle.timeline`، وإضافة النقر على المدة للتبديل إلى `-Remaining`.
4. حفظ إعدادات `VideoLook` والـ Crop داخل `PresetPayload`.

### المسار الثالث — الوصول إلى التطابق الكامل مع فيجما
1. إعادة تصميم هيكل المكتبة (شريط الأيقونات السباعي + الأقسام الستة لـ `Home` + تصنيف الموسيقى بالألبوم/الفنان/النوع مع استخراج أغلفة الألبومات + قوائم السياق في المكتبة + 16 خيار ترتيب).
2. إضافة نوافذ: `Add Subtitles to Folder/Playlist`، `New Playlist`، `Open Disc`، وقائمة التطبيق العلوية + مبدّل `Profiles`.
3. إضافة `Global Hotkeys`، `System Tray`، مسار `NV12 + wgpu` لدعم 4K بسلاسة، واستكمال الإعدادات المتقدمة (التحديثات، السجلات، الظل والخلفية للترجمة، التحكم عن بُعد عبر الويب).
