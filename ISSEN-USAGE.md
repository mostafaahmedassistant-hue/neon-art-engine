# مؤثرات ISSEN في أفلامك

## التشغيل
محتاج: Rust و ffmpeg و python3 + numpy. التشغيل بـ `sh` (على ويندوز استخدم Git Bash أو WSL).

    cargo build --release
    sh tools/make-film.sh films/issen-demo.2d.film out.mp4

السكريبت بيرندر الفيلم، ويولّد الصوت من سطور `issen`، ويجمعهم في mp4.

## القواعد
- السطر يتكتب جوه الـ shot في ملف `.2d.film`.
- `f0 f1`: أرقام الفريمات من أول **الفيلم** (24 فريم = ثانية). `f1` مش داخل.
- `x y`: نسبة من الشاشة (0 0 فوق شمال، 1 1 تحت يمين).
- الألوان: `blue red gold green purple`.
- `style issen` (سطر منفصل) بيدي الفيلم الألوان والحدود بتاعة الأنمي.

## الأوامر
| الأمر | بيعمل |
|---|---|
| `issen aura f0 f1 x y لون` | هالة وبرق حوالين نقطة (وسط الجسم) |
| `issen beam f0 f1 x0 y0 x1 y1 لون` | تيار طاقة من نقطة لنقطة |
| `issen clash f0 f1 x y` | كرة صدام أزرق/أحمر |
| `issen slash f x0 y0 x1 y1 لون` | ضربة سيف بخط ضوء وفلاش |
| `issen flash f` | فلاش أبيض |
| `issen shake f0 f1 قوة` | اهتزاز كاميرا (جرّب 24) |
| `issen fighter f0 f1 لون اتجاه حجم شعر مفاتيح...` | مقاتل بمفاصل |

## المقاتل
- الاتجاه: `right` أو `left`. الحجم: `1.0` للعادي. الشعر: `short` أو `long`.
- المفتاح: `فريم:وضعية@x,y` و `x,y` مكان **القدمين**. الحركة بين المفاتيح ناعمة.
- الوضعيات: `guard` وقفة، `charge` تجهيز، `thrust` دفع طاقة، `ready` استعداد للجري،
  `runloop` جري، `cut` ضربة، `down` تنزيل السيف، `hurt` إصابة، `kneel` على الركبة.

مثال:

    issen fighter 0 72 blue right 1.0 short 0:guard@0.2,0.88 24:ready@0.2,0.88 36:runloop@0.4,0.88 48:cut@0.8,0.88

## حدود
- المقاتلين ظلال؛ الحركة دي **مش** بتشتغل على شخصيات `char` المرسومة.
- المؤثرات بتترسم فوق كل حاجة، ومنها الترجمة.
- لقطة العين وعنوان 一閃 مش أوامر؛ موجودين في العرض الأصلي بس:
  `cute3d-render out.png --kit issen --size 1920x1080 --t 5.6`
- الصوت للمؤثرات بس، ومش بيضم حوار `says`.

## تحريك الشخصيات المرسومة (`char`)

    char sara pose stand expr determined at 0.25 0.9155 scale 1.25
    issen move sara right blue 0:guard@0.25 24:charge@0.25 88:run@0.32 105:cut@0.66

- `issen move الاسم اتجاه سيف مفاتيح...`: الاسم زي سطر `char`، والسيف لون أو `none`.
- المفتاح: `فريم:وضعية@x` (مكان الشخصية أفقيًا بس).
- الوضعيات: `guard charge thrust ready run cut down hurt kneel raise`.
- الكوع والركبة بيتنوا. مفيش نط.
- خلفية مناسبة للمعارك العرضية: `bg issen_arena`، وحط `at x 0.90` في سطر `char`.
- `style issen` على الشخصيات الصغيرة بيسوّد العينين؛ شيله أو كبّر `scale`.
- مثال كامل: `films/issen-chars.2d.film`

## الشخصيات الجاهزة (neon-character-models)
انسخ فولدرات `models/*` من الـ repo جوه `assets2d/models/` (المحرك جواه 3 بس: blue-duelist, red-duelist, sheet08-10-king).

    issen actor 0 144 blue-duelist right 0.62 0:guard@0.24,0.88 88:run@0.34,0.88 105:cut@0.82,0.88

- `issen actor f0 f1 اسم_الفولدر اتجاه الطول مفاتيح...`، والطول نسبة من الشاشة.
- الوضعيات: `guard charge thrust ready run cut down hurt kneel`. الوش بيتغير مع الوضعية.
- الأجزاء مقصوصة من صورة: الحركة الكبيرة بتبين فراغات.
- مثال: `films/issen-neon.2d.film`

## كل الشخصيات
الـ60 كلهم في `assets2d/models/` وأساميهم في `MODELS.md`. شغّل المحرك من فولدره، أو حط `CUTE3D_MODELS=/مسار/models`.

## تحريك أي موديل: `issen do`
```
issen do <من> <لـ> <الموديل> right|left <الطول> <الحركة> <x>,<y> [<x2>,<y2>]
```
- الحركات: `idle walk run jump wave talk bow cheer sad attack dance`
- النقطة التانية اختيارية: الشخصية تتنقل ليها.
- كل جسم بيتحرك بأسلوبه حسب `body` في `model.json`:
  `slim heavy athletic child elder gentle robe dancer seated crawl twins support`
- `reach` = قد إيه الموديل يتبع الحركة `[الجسم, الراس, الدراعين, الرجلين]`. الموديلات الأصلية (58) عندها `"arms": "joined"`: الدراع جزء من الجسم ومش بيتقص، فحركته خفيفة. الموديلات الجديدة من `add_model.py` دراعها منفصل وبيتحرك كامل.
- أمثلة: `films/do-demo.2d.film` و`films/moves-test.2d.film`.

## الحركة من تسجيلات حقيقية
`walk run jump wave attack dance` جاية من موشن كابتشر (CMU Graphics Lab, mocap.cs.cmu.edu، مجاني حتى للتجاري)، والملفات في `assets2d/motions`.
عشان تضيف حركة: نزّل ملف BVH (مثلا من github.com/una-dinosauria/cmu-mocap)، ضيفه في `CLIPS` جوه `tools/bvh2d.py`، وشغّله، وزوّد اسمه في `recorded()` و`MOVES` في `src/kit_issen.rs`.

## إضافة موديل جديد
```
python3 tools/add_model.py hero.png my-hero --body slim
```
- محتاج `pip install pillow numpy`. لو الصورة ليها خلفية: `pip install "rembg[cpu]"`.
- راجع `my-hero-joints.png`. لو المفاصل غلط: افتح `tools/joints.html`، دوس عليها، احفظ، وشغّل تاني بـ `--joints joints.json`.
- أحسن صورة: PNG شفاف، واقفة من قدام، والدراعين والرجلين بعيد عن الجسم.
- الموديل الجديد من غير وش متحرك؛ وشه هو اللي في الصورة.

## اللبس

زوّد اللبس على اسم الموديل بعلامة `+`، في `issen do` أو `issen actor`:

```
issen do 0 48 sheet05-06-average-man+pants:black+hoodie:red right 0.55 walk 0.2,0.9 0.4,0.9
```

- `coat`: الطقم بستايل الأزرق والأحمر (معطف بذيول وبنطلون وبوت)، مثال: `+coat:blue`
- القطع: `coat hoodie jacket suit armor dress robe pants`
- الألوان: `blue red gold green purple teal pink white black` أو `#rrggbb`
- اللبس بيترسم على صورة الموديل نفسه، فبياخد مقاسه وخطوط النيون ويتحرك معاه.
- مثال جاهز: `films/wardrobe.2d.film`

## مؤثرات النيون (OpenFX)

    issen fx <من> <إلى> <الاسم> <x>,<y> <الحجم> <اللون> [left]

`x,y` و`الحجم` كنسبة من الشاشة (الحجم من ارتفاعها). مثال:

    issen fx 0 24 explosion 0.5,0.5 0.8 red

الأسماء: explosion lightning vortex shield frost lantern portal meteor heal spirit
swing-samurai-slash swing-sword-slash swing-dash swing-dash-strike swing-fireball
swing-fire-fist swing-ground-pound swing-gunshot swing-arrow-shot swing-boomerang

الألوان: blue red gold green purple pink teal white
بعض مؤثرات swing مرسوم معاها السلاح (سيف أو قوس).
تجربة الكل: `sh tools/make-film.sh films/fx-demo.2d.film fx.mp4`

## تحويل أي صورة لستايل النيون
    python3 tools/stylize.py in.png out.png --colour blue            # الصورة كلها
    python3 tools/stylize.py in.png out.png --colour red --cutout    # الشخصية بس
    python3 tools/add_model.py hero.png my-hero --style blue --body slim   # موديل جديد بالستايل
--cutout و add_model محتاجين: pip install rembg[cpu] pillow numpy

## حركة الموديلز

    issen do <أول فريم> <آخر فريم> <الموديل> <right|left> <الطول> <الحركة> <x>,<y> [<x2>,<y2>]

- الحركات: idle walk run jump wave talk bow cheer sad attack dance
- أكتر من حركة ورا بعض بانتقال ناعم: `walk:56+attack:40+idle` (الرقم = عدد الفريمات).
- الموديل بيتحرك كقطعة واحدة، من غير قص، فالدراع حركته صغيرة.
  لموديل دراعه مرسوم منفصل فعلاً: حط `"rig": "layers"` في `model.json`.

### حركة خاصة لكل موديل: `own`

    issen do 0 95 sheet06-02-ballerina right 0.6 own 0.5,0.93
    issen do 0 143 red-duelist left 0.6 walk:56+own 0.9,0.93 0.7,0.93

كل موديل ليه حلقة متصممة له (في `model.json` تحت `own`). لتعديلها غيّر صفه في
`tools/own_motion.py` وشغّله: `python3 tools/own_motion.py` (من غير بناء تاني).
