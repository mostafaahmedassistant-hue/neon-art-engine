# الشخصيات

63 موديل بالستايل الأصلي الأول (أنمي/نيون مفصّل: سيلويت غامق ممتلئ، حافة
نيون مضيئة، تفاصيل لبس داخلية) مرجّعة 2026-12-28 من أصول `engine-standing`
ومتنضّفة (`tools/make_anime_models.py`): الخلفية الزرقاء/الماجنتا اتشالت،
النقط والهالة الشفافة اتشالت، الثقوب اتملت، من غير وشوش. كل موديل:
`body.png` + `trunk.png` + `arm_left.png` + `arm_right.png` (layered، دراع
حرة مقصوصة من بكسلات الأصل نفسه) + `parts/*.png` و`model.json` بمحاور
المفاصل الأصلية. نفس الأسماء عشان الأفلام الموجودة تشتغل.
إعادة التوليد: `python3 tools/make_anime_models.py`

حدود صريحة: بقايا خلفية صغيرة لسه باينة في موديلات قليلة (ballerina/dancer/
baby-crawling/short-fat-round)، ودراع wheelchair/twins/baby-crawling فاضية
لأن وضعهم خاص (قاعد/توأم/بيحبي) فالجسم كله في trunk.

## Models sheet image (2026-12-29)
`assets2d/backgrounds/models-sheet.jpg` is the user-supplied 60-model sheet, usable in any 2D film as `bg models_sheet` (shown whole, undistorted, no sky/city/street over it). Proof film: `films/models-sheet.2d.film`.
