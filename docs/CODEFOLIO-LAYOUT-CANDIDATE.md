# 代码研读 · 独立结构候选（未注册）

目标对应 PRD 编程教程：不是工序表换色，而是作者精确指定的示例题名＋完整代码＋编者说明。利用现有 CommonMark 完整围栏识别与已验证的 EPUB 字面代码渲染，宽屏左侧完整代码、右侧紧邻的确切作者说明；题名跨栏。窄屏、禁用 CSS 及纸书保持题名→代码→说明原序，长代码软换行不改变源内容。不生成示例、推断语言、执行代码、自动插入解释或行号。

独立校验 helper 接受一章零基索引、精确题名、代码内每个原始行和明确说明；只在唯一相邻完整围栏中匹配，空行/缩进/尾空白不猜测、不裁剪。缺失、重复匹配、代码改变、围栏不完整、标签改动或超限时拒绝。渲染仅转义代码，不运行。三项实际 helper 测试通过，包括语义顺序、HTML 字符转义、代码空白和拒绝反例。

仍待生产 pipeline/CLI 与 native builder 明确登记，并验证整个候选与普通 EPUB 的原文、章目录、代码及说明精确一致；现有通用围栏渲染器不能未经声明把其他作者块覆盖。本候选不增加已注册/出版级计数，不代表屏幕/读器/印刷验收。

## Follow-up actual browser projection

On Chromium 158.0.8127.108, the previous 58em viewport threshold kept this
candidate stacked even at the 778px audit target. The font-relative container
query now opens the code/author-note pair at 778px normal text (428px code,
268px note) and returns to one 701px column at 200%. At nominal 320px it
stays linear; the added prose gutter was 12.8px per side at normal text
and 24px at 200%. Prose is start-aligned. Exact code, including indentation,
blank lines, angle brackets and trailing spaces, did not change.

Actual CSS-enabled candidate cases had zero horizontal overflow. All eight
candidate cases and two CSS-on normal literary controls had 7/7 sampled
text nodes with visible rectangles. **Compatibility hold:** at 320px with
both CSS disabled and 200% text, Chromium's default literal pre overflowed
by 23px, the same as before. CSS cannot correct a disabled stylesheet,
and no code edits, soft breaks or invisible characters were introduced to
make this fixture pass. Scrolled transient screenshots were inspected.
Measured post-fix EPUB: 18,039 B,
SHA-256 c77f7d8c9b71c4e418f168ef8e15458141233a3753bb72a4b0e6bb79e7b5904d.
CSS source SHA-256 0342a4243877bbeb1671e8fcf972bad55a41096405d1c1768685b92e0ce790f3.
No retained artifacts; no device reader or print certification.
