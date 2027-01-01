<div dir="rtl">

# term-rtl

**العربية معكوسة في Claude Code على Ghostty؟ هذا هو الحل لجهاز الماك.**

[English](README.md)

**قبل**

![Claude Code في Ghostty والنص العربي معكوس ومفكك](docs/before.png)

**مع term-rtl**

![الرد نفسه بحروف متصلة وترتيب صحيح ومحاذاة إلى اليمين](docs/after.png)

## التثبيت

الصق هذا السطر في الطرفية:

<div dir="ltr">

```sh
curl -fsSL https://raw.githubusercontent.com/MarwanBz/term-rtl/main/install.sh | sh
```

</div>

افتح تبويبًا جديدًا وشغّل `claude` كالمعتاد. انتهى.

يصلح أيضًا الفارسية والأردية والعبرية، ويعمل مع OpenCode وCodex. تحتاج إلى ماك بمعالج Apple.

## الإزالة

<div dir="ltr">

```sh
term-rtl uninstall
```

</div>

## أين يعمل

- مجرّب على Ghostty.
- يُفترض أن يعمل على Kitty وAlacritty وWezTerm، لكنه لم يُجرَّب عليها بعد.
- يوقف نفسه في VS Code وTerminal.app وiTerm2، لأن النص قد يُرتَّب هناك مسبقًا.

لإبقاء النص على اليسار: `export TERM_RTL_ALIGN=left`

## حدود معروفة

- النص الذي تحدده بالطرفية نفسها يُنسخ معكوسًا.
- السطر الإنجليزي بالكامل داخل فقرة عربية يبقى على اليسار.
- تضيع الروابط القابلة للنقر والخط المشطوب في الأسطر العربية.
- بعض حروف البشتو والكردية والسندية لا تتصل.

الرخصة: [MIT](LICENSE)

</div>
