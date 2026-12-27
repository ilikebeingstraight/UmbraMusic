### App interface.

status-upload-complete = اكتمل الرفع ({ $count }). قد يستغرق YouTube Music دقيقة لمعالجة المقاطع الصوتية.
status-upload-failed = فشل الرفع: { $details }
status-upload-partial = تم الرفع: { $count }. فشل: { $details }
status-upload-duplicate = { $name } (موجود بالفعل في ملفاتك المرفوعة)
status-waiting-transfer = بانتظار انتهاء النقل للإضافة إلى الموسيقى التي أعجبتك…
status-liking-progress = جارٍ إضافة الإعجابات: { $done } من { $total }…
status-unliking-progress = جارٍ إزالة الإعجابات: { $done } من { $total }…
status-playlist-created = تم إنشاء قائمة التشغيل
status-new-playlist-tracks = المقاطع المضافة إلى قائمة التشغيل الجديدة: { $count }
status-playlist-added = تمت الإضافة إلى قائمة التشغيل
status-playlist-updated = تم تحديث قائمة التشغيل
status-picture-unreadable = تعذّرت قراءة تلك الصورة. جرّب JPEG أو PNG أو WebP.
status-playlist-sorted = تم فرز قائمة التشغيل
status-playlist-sort-failed = تعذّر فرز قائمة التشغيل
status-playlist-move-failed = لم يقبل YouTube Music هذا النقل
status-library-saved = تم الحفظ في المكتبة
status-library-removed = تمت الإزالة من المكتبة
status-unsubscribed = تم إلغاء الاشتراك
status-subscribe-failed = تعذّر الاشتراك
status-unsubscribe-failed = تعذّر إلغاء الاشتراك
status-like-success = الإعجابات المضافة: { $count }
status-like-refused = لم يقبل YouTube Music هذا التغيير. حاول مرة أخرى بعد قليل.
status-refused-count = رفض YouTube Music: { $count }
status-removed-liked = تمت الإزالة من الأغاني التي أعجبتك
status-download-batch = جارٍ تنزيل المقاطع الصوتية: { $count }
status-download-collection = جارٍ التنزيل من «{ $title }»: { $count }
status-download-stopped = تم إيقاف تنزيل{ $name }: تم حفظ { $songs }
status-download-already = تم التنزيل مسبقاً
status-download-name-already = «{ $title }» منزّل مسبقاً
status-download-done = تم تنزيل{ $name }: { $songs }
status-download-already-count = { $count } موجودة مسبقاً
status-download-fail-count = تعذّر تنزيل { $count } ({ $details })
status-play-premium = يتطلب «{ $title }» اشتراك YouTube Music Premium
status-play-sign-in = سجّل الدخول لتشغيل «{ $title }»
status-age-restricted = المحتوى مقيّد بفئة عمرية
status-songs = { $count ->
    [zero] { $count } أغنية
    [one] أغنية واحدة
    [two] أغنيتان
    [few] { $count } أغانٍ
    [many] { $count } أغنية
   *[other] { $count } أغنية
}
status-episodes = { $count ->
    [zero] { $count } حلقة
    [one] حلقة واحدة
    [two] حلقتان
    [few] { $count } حلقات
    [many] { $count } حلقة
   *[other] { $count } حلقة
}
# { $shown } is { $count } written short: "1.2M".
status-plays = { $count ->
    [zero] { $shown } استماع
    [one] استماع واحد
    [two] استماعان
    [few] { $shown } استماعات
    [many] { $shown } استماعاً
   *[other] { $shown } استماع
}
status-subscribers = { $count ->
    [zero] { $shown } مشترك
    [one] مشترك واحد
    [two] مشتركان
    [few] { $shown } مشتركين
    [many] { $shown } مشتركاً
   *[other] { $shown } مشترك
}
status-download-quoted-title = «{ $title }»
discord-view-artist = عرض الفنّان
discord-view-album = عرض الألبوم
status-kept-downloaded = يبقى منزَّلاً: الأغاني التي تُضاف إلى قائمة التشغيل هذه تُنزَّل أيضاً
status-not-kept-downloaded = لم يعد يبقى منزَّلاً. الأغاني المنزَّلة من قبل تبقى
status-resumed-at = المتابعة من حيث توقفت، عند { $time }
status-downloads-moved = أصبحت الموسيقى الآن في مجلد Umbra
status-downloads-moved-but = { $count ->
    [zero] لم يتبقَّ أي ملف في المجلد القديم
    [one] تعذّر نقل ملف واحد، وما زال في المجلد القديم
    [two] تعذّر نقل ملفين، وما زالا في المجلد القديم
    [few] تعذّر نقل { $count } ملفات، وما زالت في المجلد القديم
    [many] تعذّر نقل { $count } ملفًا، وما زالت في المجلد القديم
   *[other] تعذّر نقل { $count } ملف، وما زالت في المجلد القديم
}
status-downloads-not-moved = تعذّر نقل الموسيقى. ما زالت في المجلد القديم.

status-added-playlists = 
    { $count ->
        [zero] لم تُضف إلى أي قائمة
        [one] أُضيفت إلى قائمة التشغيل
        [two] أُضيفت إلى قائمتين
        [few] أُضيفت إلى { $count } قوائم
        [many] أُضيفت إلى { $count } قائمة
       *[other] أُضيفت إلى { $count } قائمة
    }
status-removed-playlists = 
    { $count ->
        [zero] لم تُزل من أي قائمة
        [one] أُزيلت من قائمة التشغيل
        [two] أُزيلت من قائمتين
        [few] أُزيلت من { $count } قوائم
        [many] أُزيلت من { $count } قائمة
       *[other] أُزيلت من { $count } قائمة
    }
status-playlists-updated = تم تحديث قوائم التشغيل
status-speed-dial-pinned = ثُبّتت في «الاستماع مجددًا»
status-speed-dial-unpinned = أُلغي تثبيتها من «الاستماع مجددًا»
status-hidden-from-sidebar = أُخفيت من الشريط الجانبي. أظهرها من قائمتها في «المكتبة › قوائم التشغيل».
status-upload-premium = الأغاني المرفوعة تحتاج حاليًا إلى YouTube Music Premium في هذا التطبيق
status-monthly-audience = { $count ->
    [zero] { $shown } مستمع شهريًا
    [one] { $shown } مستمع شهريًا
    [two] { $shown } مستمعان شهريًا
    [few] { $shown } مستمعين شهريًا
    [many] { $shown } مستمعًا شهريًا
   *[other] { $shown } مستمع شهريًا
    }
status-kept-cleaned-up = { $count ->
    [zero] لم تُحذف أي أغنية
    [one] حُذفت أغنية واحدة أُزيلت من قائمة منزّلة
    [two] حُذفت أغنيتان أُزيلتا من قوائم منزّلة
    [few] حُذفت { $count } أغانٍ أُزيلت من قوائم منزّلة
    [many] حُذفت { $count } أغنية أُزيلت من قوائم منزّلة
   *[other] حُذفت { $count } أغنية أُزيلت من قوائم منزّلة
    }
status-settings-exported = تم تصدير الإعدادات
status-settings-export-failed = تعذّر تصدير الإعدادات: { $error }
status-settings-imported = تم استيراد الإعدادات. جارٍ إعادة التشغيل…
status-settings-not-a-settings-file = هذا ليس ملف إعدادات من هذا التطبيق، أو أنه تالف. لم يتغير شيء.
status-settings-from-newer-app = هذه الإعدادات من إصدار أحدث من التطبيق. حدّثه أولًا. لم يتغير شيء.
status-settings-file-empty = لا توجد إعدادات في هذا الملف. لم يتغير شيء.
status-settings-file-unreadable = تعذّرت قراءة الملف. لم يتغير شيء.
status-settings-bad-value = في الملف قيمة لا يستطيع التطبيق استخدامها لـ«{ $setting }». لم يتغير شيء.
