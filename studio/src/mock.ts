// 浏览器内 mock 服务：无 Tauri 运行时（纯前端 demo / vitest）下模拟 IPC 命令。
// 与 src/ipc.ts 的契约一致；复杂逻辑复用 core/diff 与 core/preflight。
import type {
  AssetsReportDto,
  BookAst,
  BuildOptions,
  BuildReportDto,
  ChapterDto,
  VisualPreviewDto,
} from './types';
import { diffText } from './core/diff';
import { computePreflight } from './core/preflight';
import { orderedChapters } from './core/outline';
import { mockApplyPatches, mockAutoFix, mockPreviewHtml, mockProofread, mockSearchReplace } from './core/editing';

// 与 samples/*.txt（abf-studio-core 内嵌示例）同构的样例书稿，供浏览器 mock 模式演示。
// 块类型与真实摄取一致：标题 / 段落 / 诗行组 / 语义块（对话 / 舞台指示 / 习题 / 知识点 / 旁注）。
type MockBlock = string | { verse: string[] } | { kind: import('./types').BlockKindName; text: string };
interface SampleDef {
  id: string;
  title: string;
  author: string;
  description: string;
  subject: string;
  series?: [string, string];
  chapters: Array<[string, MockBlock[]]>;
}

const SAMPLES: SampleDef[] = [
  {
    id: 'shanhai',
    title: '山海异闻录',
    author: '青梧',
    description: '少年背着行囊走进常年云雾不散的山海之间，循着一卷古图寻找镇压千年的异兽，却在山雨欲来之际撞破了族老守了一生的秘密。',
    subject: '志怪 · 奇幻',
    series: ['山海异闻', '1'],
    chapters: [
      ['第一章　山雨', [
        '山雨欲来,风满楼。少年立在断崖之上,衣袂被狂风撕扯得猎猎作响。远处的云海翻涌如沸，隐约有巨影在其中穿行，那是传说中镇压了千年的异兽。',
        '「山中有异，勿近。」族老的告诫犹在耳畔。可少年手里攥着的那半卷古图，分明指向云海深处。他知道，再往前一步，就再没有回头的路。',
        '脚下青石被雨水浸得发亮。他深吸一口气，把斗笠压低了几分，一步一步走向山门。',
      ]],
      ['第二章　古卷', [
        '藏经阁深处，一盏残灯摇曳。泛黄的古卷在少年指尖缓缓展开，墨迹如新。卷首绘着九座连绵的山脉，山下压着一行小字，笔力遒劲，却因年岁久远而模糊难辨。',
        '注：九山之说见于《山海经·西山经》，本文取其「山镇异兽」一支，余说不取。',
        '他屏住呼吸，一字一顿地辨认，额头沁出细密的汗珠。念到最后一字时，古图忽然发烫，九座山脉的位置竟与图上分毫不差。',
        '＊　＊　＊',
        '「原来不是我在找山。」少年低声道，「是山在等我。」',
      ]],
      ['第三章　入山', [
        '晨雾未散，少年背起行囊，沿着青石小径一步步走向深山。路旁的野草沾满露水，打湿了他的裤脚，凉意顺着脚踝一路攀爬。',
        '行至半山，云海忽然裂开一线。九座山峰自雾中依次浮出，宛如九枚沉在水底的印章。少年取出古图，图纸无风自动，缓缓指向正中那座最高的山峰。',
        '他知道，山海异闻的第一页，要从今日写起。',
      ]],
    ],
  },
  {
    id: 'fanren',
    title: '凡人小传',
    author: '沈遇',
    description: '镇上唯一还在替人挑水的陈阿四，用两只木桶和一眼只有他找得到的山泉，在修志人的水费簿上留下了四个字。',
    subject: '短篇 · 世情',
    chapters: [
      ['第一章　挑水', [
        '镇子东头有口老井，井沿被绳子磨出十几道深槽。天不亮，陈阿四就挑着两只木桶来了，他是镇上唯一还在替人挑水的人。',
        '一担水两文钱，送到哪家就记在哪家门后的粉牌上。镇上人说他傻，放着码头的力气活不干，偏要挣这辛苦钱。阿四不辩，只是笑，把水倒进缸里，连一滴都不洒在外头。',
        '＊　＊　＊',
        '那年大旱，老井见了底。镇上人排着长队去十里外的河沟，回来时桶里只剩半桶泥浆。唯有阿四家的缸是满的——没人知道，他每夜都去后山，守着那眼只有他找得到的泉。',
      ]],
      ['第二章　留名', [
        '后来镇上通了自来水，老井封了，粉牌上的字迹也淡了。有人提议给阿四立块碑，他连连摆手：挑水的人，要什么名。',
        '再后来，镇里修志，翻遍旧档，只在一张水费簿上找到四个字：陈阿四，谨记。',
        '修志的人想了想，把这四个字原样抄了进去。千百个挑水的人里，总算留下了一个名字。',
      ]],
    ],
  },
  {
    id: 'shici',
    title: '山行小集',
    author: '临溪',
    description: '一位旅人在山路与灯下写下的短诗小集：山雨、夜泊、灯花，与一路的风声。',
    subject: '诗集 · 原创示例',
    chapters: [
      ['第一辑 山行', [
        '山雨',
        { verse: ['小雨初收石径斜，', '一溪新水绕谁家。', '牧童不管蓑衣湿，', '折得桃花当伞遮。'] },
        '空山',
        { verse: ['山空松子落，', '涧静石苔青。', '坐久不知暮，', '钟声隔水听。'] },
        '夜泊',
        { verse: ['夜泊无灯星满川，', '一篙撑月到门前。', '邻家犬吠知人过，', '惊起沙鸥掠水眠。'] },
        '第一百级',
        { verse: ['你把远山叠进衣袖，', '一路走，一路解开封口。', '风替你数着石阶，', '数到第一百级，', '门就开了。'] },
      ]],
      ['第二辑 灯下', [
        '补衣',
        { verse: ['灯下补秋衣，', '线长夜未阑。', '明朝山路上，', '风急且加衫。'] },
        '灯花',
        { verse: ['小院无人月自明，', '一庭花影伴虫声。', '夜深读罢还回首，', '纸帐灯花落五更。'] },
      ]],
      ['后记', [
        '这些诗都写在路上，所见即所录，归来后不再删润，只留着当时的雨声、水声与一盏灯的影子。若有人从这些句子里认出某一段山路，那便是它最好的去处。',
      ]],
    ],
  },
  {
    id: 'kewen',
    title: '山行讲义',
    author: '讲义编写组',
    description: '一页课堂讲义示例：知识点框、例题与习题、舞台指示与师生对白，演示教材与剧本语义块。',
    subject: '教材 · 讲义示例',
    chapters: [
      ['第一讲　读诗的方法', [
        { kind: 'knowledge', text: '【知识点】读古诗先看题目与作者，再逐句找出写景与抒情的词。' },
        { kind: 'sidebar', text: '【旁注】本讲选自课堂讲义第一册。' },
        { kind: 'exercise', text: '【例题】「停车坐爱枫林晚」中的「坐」是什么意思？' },
        { kind: 'exercise', text: '【习题】用自己的话说说「霜叶红于二月花」的画面。' },
        { kind: 'exercise', text: '【答案】经霜的枫叶比二月的春花还要红艳。' },
        '课堂片段',
        { kind: 'stage_direction', text: '【舞台】上课铃响，先生执书走上讲台，学生起立。' },
        { kind: 'dialogue', text: '先生：今天我们一起读杜牧的《山行》。' },
        { kind: 'dialogue', text: '学生：老师，题目里的「山行」是什么意思？' },
        { kind: 'dialogue', text: '先生：是在山间行走的意思。' },
        { kind: 'dialogue', text: '先生：请大家先读第一句。' },
        { kind: 'dialogue', text: '学生：远上寒山石径斜。' },
        { kind: 'knowledge', text: '【知识点】「斜」在这里读 xiá，与「家」「花」押韵。' },
      ]],
    ],
  },
];

function toAst(def: SampleDef, sourceKind: string): BookAst {
  const textOf = (p: MockBlock): string => (typeof p === 'string' ? p : 'verse' in p ? p.verse.join('') : p.text);
  const chapters: ChapterDto[] = def.chapters.map(([title, paras], i) => ({
    id: `ch${String(i + 1).padStart(3, '0')}`,
    title,
    blocks: [
      { kind: 'heading', level: 1, text: title },
      ...paras.map((p) =>
        typeof p === 'string'
          ? ({ kind: 'paragraph' as const, text: p })
          : 'verse' in p
            ? ({ kind: 'verse' as const, text: p.verse.join('\n') })
            : ({ kind: p.kind, text: p.text }),
      ),
    ],
    word_count: paras.reduce((s, p) => s + Array.from(textOf(p)).length, 0),
  }));
  return {
    title: def.title,
    author: def.author,
    language: 'zh-CN',
    description: def.description,
    subject: def.subject,
    series_name: def.series?.[0],
    series_index: def.series?.[1],
    chapters,
    total_blocks: chapters.reduce((s, c) => s + c.blocks.length, 0),
    word_count: chapters.reduce((s, c) => s + c.word_count, 0),
    source_kind: sourceKind,
    source_encoding: sourceKind === 'epub' ? undefined : 'UTF-8',
    encoding_confidence: sourceKind === 'epub' ? undefined : 0.99,
  };
}

/** 按示例 id（或被当作 id 的任意文件名）取样例；未命中时回落到第一部。 */
export function sampleBook(idOrPath = ''): BookAst {
  const key = idOrPath.toLowerCase();
  const def = SAMPLES.find((s) => key.includes(s.id) || key.includes(s.title)) ?? SAMPLES[0];
  return toAst(def, key.endsWith('.epub') ? 'epub' : 'txt');
}

// 与 abf-visual `CoverPalette::from_index` 保持一致，保证浏览器 demo 与 Tauri 下的配色相同。
function paletteColors(palette: number): { bg: string; fg: string; accent: string } {
  const sets = [
    { bg: '#1f2a37', fg: '#f5efe1', accent: '#c9a227' },
    { bg: '#f6f0e4', fg: '#3b3226', accent: '#8c5a3c' },
    { bg: '#0f172a', fg: '#e2e8f0', accent: '#38bdf8' },
    { bg: '#2d1b2e', fg: '#f3e8ee', accent: '#e07a5f' },
    { bg: '#10231a', fg: '#e6f2e9', accent: '#7fae8b' },
    { bg: '#26201a', fg: '#efe6d8', accent: '#b38b59' },
  ];
  return sets[palette % sets.length];
}

function coverSvg(title: string, palette: number): string {
  const c = paletteColors(palette);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="2560" viewBox="0 0 1600 2560" preserveAspectRatio="xMidYMid meet">` +
    `<rect width="1600" height="2560" fill="${c.bg}"/>` +
    `<rect x="120" y="120" width="1360" height="2320" fill="none" stroke="${c.accent}" stroke-width="6"/>` +
    `<text x="800" y="1180" fill="${c.fg}" font-size="150" font-family="'Noto Serif SC',serif" text-anchor="middle">${escapeXml(title)}</text>` +
    `<line x1="520" y1="1300" x2="1080" y2="1300" stroke="${c.accent}" stroke-width="4"/>` +
    `<text x="800" y="1420" fill="${c.accent}" font-size="64" font-family="'Noto Serif SC',serif" text-anchor="middle">AutoBookForge</text>` +
    `</svg>`
  );
}

function bannerSvg(text: string, palette: number): string {
  const c = paletteColors(palette);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="240" viewBox="0 0 1200 240" preserveAspectRatio="xMidYMid meet">` +
    `<rect width="1200" height="240" fill="${c.bg}"/>` +
    `<line x1="80" y1="120" x2="400" y2="120" stroke="${c.accent}" stroke-width="3"/>` +
    `<text x="600" y="140" fill="${c.fg}" font-size="72" font-family="'Noto Serif SC',serif" text-anchor="middle">${escapeXml(text)}</text>` +
    `<line x1="800" y1="120" x2="1120" y2="120" stroke="${c.accent}" stroke-width="3"/>` +
    `</svg>`
  );
}

function openingSvg(palette: number): string {
  const c = paletteColors(palette);
  // 与引擎一致：卷首页只画纹样，书名由护封版式叠加。
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="1600" viewBox="0 0 1200 1600" preserveAspectRatio="xMidYMid meet">` +
    `<rect width="1200" height="1600" fill="${c.bg}"/>` +
    `<rect x="70" y="70" width="1060" height="1460" fill="none" stroke="${c.accent}" stroke-width="3" opacity="0.55"/>` +
    `<circle cx="600" cy="760" r="330" fill="none" stroke="${c.accent}" stroke-width="4" opacity="0.7"/>` +
    `<circle cx="600" cy="760" r="250" fill="none" stroke="${c.accent}" stroke-width="2" opacity="0.45"/>` +
    `<path d="M270 900 Q440 700 600 860 T930 820" fill="none" stroke="${c.fg}" stroke-width="3" opacity="0.6"/>` +
    `<path d="M300 1010 Q470 850 610 960 T905 940" fill="none" stroke="${c.fg}" stroke-width="2" opacity="0.35"/>` +
    `<line x1="470" y1="1240" x2="730" y2="1240" stroke="${c.accent}" stroke-width="4"/>` +
    `</svg>`
  );
}

function escapeXml(s: string): string {
  return s.replace(/[<>&'"]/g, (m) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', "'": '&apos;', '"': '&quot;' }[m] as string));
}

// 与 abf-layout `Category::ALL` / `category_catalog()` 同构的品类默认模板包目录。
const CATEGORY_CATALOG: import('./types').TemplateInfo[] = [
  { id: 'novel', family: '', category: 'novel', name: ['小说', 'Novel'], blurb: ['沿用排版预设，首行缩进成段', 'Keeps the preset; indented paragraphs'], font_scale: 1, title_page: false, vertical: false },
  { id: 'textbook', family: '', category: 'textbook', name: ['教材', 'Textbook'], blurb: ['段间留白不缩进，章标题左侧色条', 'Flush paragraphs with spacing; accent-bar headings'], font_scale: 1, title_page: false, vertical: false },
  { id: 'poetry', family: '', category: 'poetry', name: ['诗集', 'Poetry'], blurb: ['诗行居中按行排布，疏朗行距，附扉页', 'Centered verse lines, airy leading, with a title page'], font_scale: 1.05, title_page: true, vertical: false },
  { id: 'academic', family: '', category: 'academic', name: ['学术', 'Academic'], blurb: ['标题左对齐，紧凑行距', 'Left-aligned headings, compact leading'], font_scale: 0.94, title_page: false, vertical: false },
  { id: 'children', family: '', category: 'children', name: ['童书', 'Children'], blurb: ['大字号、宽行距，附扉页', 'Large type and wide leading, with a title page'], font_scale: 1.25, title_page: true, vertical: false },
];

// 与 abf-layout `TEMPLATES`（40 套）同构的精排模板矩阵。
type TplRow = [string, string, string, string, string, string, string, number, boolean, boolean];
const TPL_ROWS: TplRow[] = [
  // 一、严肃文学与经典
  ['penguin-minimal', 'classic', 'novel', '企鹅平装极简', 'Penguin Paperback Minimal', '暖白底、橙红点缀、克制标题', 'Warm paper, orange accent, restrained headings', 1, true, false],
  ['iwanami-vertical', 'classic', 'novel', '岩波新书竖排', 'Iwanami Shinsho Vertical', '竖排右起、紧凑行距、蓝色点缀', 'Vertical-RL, tight leading, blue accent', 1, true, true],
  ['classic-thread', 'classic', 'novel', '古典线装', 'Thread-bound Classic', '米黄纸色、楷体正文、线装题签', 'Rice-paper tone, kai body, thread-bound title', 1, true, false],
  ['modern-essay', 'classic', 'novel', '现代散文留白', 'Modern Essay Whitespace', '无衬线正文、宽行距、大留白', 'Sans body, wide leading, generous whitespace', 1, false, false],
  ['bilingual-translation', 'classic', 'novel', '译作双语对照', 'Bilingual Translation', '原文与译文分段对照、靛蓝点缀', 'Source and translation paired, indigo accent', 1, true, false],
  ['short-story', 'classic', 'novel', '短篇小说集', 'Short Story Collection', '篇名居左、暗红点缀、篇篇起新页', 'Left story titles, wine accent, each story starts a page', 1, true, false],
  ['poetry-special', 'classic', 'poetry', '诗歌专排', 'Poetry Special', '诗行居中按行排布、疏朗行距、附扉页', 'Centered verse lines, airy leading, title page', 1.05, true, false],
  ['script-dialogue', 'classic', 'novel', '剧本/对话体', 'Script & Dialogue', '角色台词缩进、舞台指示灰色居中', 'Indented dialogue, muted centered stage directions', 1, true, false],
  ['masters-anthology', 'classic', 'novel', '名家选集', 'Masters Anthology', '古雅纸色、宽边距、选集题签', 'Antique paper, generous margins, anthology title', 1, true, false],
  ['minimal-sketch', 'classic', 'novel', '极简白描', 'Minimal Line', '纯白底、无衬线、细线分隔', 'Pure white, sans body, hairline separators', 1, false, false],
  // 二、历史、人文与学术
  ['historical-notes', 'academic', 'academic', '史部考据（重注脚）', 'Historical Scholarship', '小字号、紧凑行距、脚注突出', 'Compact type, tight leading, prominent footnotes', 0.98, true, false],
  ['social-science', 'academic', 'academic', '社科专著', 'Social Science Monograph', '段间留白不缩进、沉稳蓝灰、附扉页', 'Flush paragraphs, calm blue-grey, title page', 1, true, false],
  ['philosophy', 'academic', 'academic', '哲学思辨', 'Philosophy', '宽行距、冷灰底、引文沉静', 'Wide leading, cool grey paper, quiet quotes', 1, false, false],
  ['letters-diary', 'academic', 'novel', '书信/日记体', 'Letters & Diary', '楷体手写感、暖纸底、日期居左', 'Kai handwriting feel, warm paper, left dates', 1, false, false],
  ['chronology', 'academic', 'academic', '年表/纪事', 'Chronicle & Chronology', '小字号、紧凑行距、条目左对齐', 'Small type, tight leading, left-aligned entries', 0.95, false, false],
  ['ancient-collation', 'academic', 'academic', '古籍点校（竖排）', 'Ancient Collation Vertical', '竖排右起、米黄纸色、楷体正文', 'Vertical-RL, rice paper, kai body', 1, true, true],
  ['bilingual-academic', 'academic', 'academic', '双语学术', 'Bilingual Academic', '紧凑双语对照、深蓝点缀', 'Compact bilingual pairing, navy accent', 0.95, true, false],
  ['biography', 'academic', 'novel', '人物传记', 'Biography', '暖棕点缀、章节左对齐、附扉页', 'Warm brown accent, left chapter heads, title page', 1, true, false],
  ['gazetteer', 'academic', 'academic', '方志档案', 'Gazetteer & Archive', '档案纸色、小字号、条目缩进', 'Archive paper, small type, indented entries', 0.95, false, false],
  ['proceedings', 'academic', 'academic', '论文集', 'Proceedings', '篇首起新页、左对齐标题、附扉页', 'Each paper starts a page, left titles, title page', 0.95, true, false],
  // 三、类型小说与轻阅读
  ['suspense-cold', 'genre', 'novel', '悬疑冷峻', 'Suspense Noir', '冷灰蓝、紧凑行距、低饱和', 'Cold slate blue, tight leading, low saturation', 1, false, false],
  ['historical-saga', 'genre', 'novel', '历史演义（章回）', 'Historical Saga', '章回装饰线、暗红点缀、古雅纸色', 'Chapter-rule ornaments, wine accent, antique paper', 1, true, false],
  ['wuxia', 'genre', 'novel', '武侠江湖', 'Wuxia', '楷体正文、朱褐点缀、疏朗段距', 'Kai body, vermilion-brown accent, airy paragraphs', 1, true, false],
  ['xuanhuan', 'genre', 'novel', '东方玄幻', 'Eastern Fantasy', '紫墨点缀、宋体正文、章首醒目', 'Violet ink accent, Song body, bold chapter heads', 1, true, false],
  ['hard-scifi', 'genre', 'novel', '硬科幻', 'Hard Sci-Fi', '青蓝点缀、无衬线、精确克制', 'Teal accent, sans body, precise and restrained', 1, false, false],
  ['cyberpunk', 'genre', 'novel', '赛博朋克', 'Cyberpunk', '暗底霓虹、高对比、冷色点缀', 'Dark ground, neon accent, high contrast', 1, true, false],
  ['light-novel', 'genre', 'novel', '轻小说', 'Light Novel', '段间留白、粉色点缀、附扉页', 'Flush paragraphs, pink accent, title page', 1, true, false],
  ['urban-romance', 'genre', 'novel', '都市言情', 'Urban Romance', '玫瑰点缀、宋体正文、柔和纸色', 'Rose accent, Song body, soft paper', 1, true, false],
  ['system-panel', 'genre', 'novel', '无限流/系统面板', 'System Panel', '绿色点缀、面板式引文、段间留白', 'Green accent, panel-style boxes, flush paragraphs', 1, false, false],
  ['horror', 'genre', 'novel', '灵异恐怖', 'Horror Dark', '暗黑底、暗红点缀、压抑行距', 'Dark ground, blood-red accent, claustrophobic leading', 1, false, false],
  ['campus-youth', 'genre', 'novel', '校园青春', 'Campus Youth', '亮蓝点缀、无衬线、清爽行距', 'Bright blue accent, sans body, fresh leading', 1, false, false],
  ['epic-fantasy', 'genre', 'novel', '奇幻史诗', 'Epic Fantasy', '琥珀点缀、宋体、卷首题签', 'Amber accent, Song body, volume title', 1, true, false],
  // 四、实用、教材与技术
  ['oreilly-tech', 'practical', 'textbook', "O'Reilly 技术书", "O'Reilly Tech", '红色点缀、无衬线、段间留白', 'Red accent, sans body, flush paragraphs', 1, true, false],
  ['programming-tutorial', 'practical', 'textbook', '编程教程（代码双模式）', 'Programming Tutorial', '等宽代码、蓝色点缀、步骤清晰', 'Monospace code, blue accent, clear steps', 1, true, false],
  ['textbook-exercises', 'practical', 'textbook', '教材/教辅（双色+习题框）', 'Textbook & Workbook', '双色套印、章标题色条、习题/知识点框', 'Two-color print, accent-bar heads, exercise boxes', 1, true, false],
  ['children-picture', 'practical', 'children', '童书/绘本（拼音注音）', "Children's Picture Book", '大字号、宽行距、字距舒展、附扉页', 'Large type, wide leading, loose tracking, title page', 1.25, true, false],
  ['business-finance', 'practical', 'textbook', '商业财经', 'Business & Finance', '藏蓝点缀、无衬线、要点清晰', 'Navy accent, sans body, clear key points', 1, true, false],
  ['magazine-columns', 'practical', 'textbook', '杂志/专栏合集（多栏网格）', 'Magazine Columns', '双栏流式、紫罗兰点缀、小字号', 'Two-column flow, violet accent, small type', 0.95, true, false],
  ['manual-guide', 'practical', 'textbook', '操作手册/指南', 'Manual & Guide', '步骤编号、青绿点缀、紧凑清晰', 'Numbered steps, teal accent, crisp and compact', 1, false, false],
  ['travel-album', 'practical', 'novel', '旅行游记/画册', 'Travel & Album', '湖蓝点缀、疏朗段距、附扉页', 'Lake-blue accent, airy paragraphs, title page', 1, true, false],
];
const TEMPLATE_CATALOG: import('./types').TemplateInfo[] = TPL_ROWS.map(
  ([id, family, category, nameZh, nameEn, blurbZh, blurbEn, font_scale, title_page, vertical]) => ({
    id, family, category, name: [nameZh, nameEn], blurb: [blurbZh, blurbEn], font_scale, title_page, vertical,
  }),
);

export async function mockInvoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  switch (cmd) {
    case 'ingest_book':
      return sampleBook(args.path as string) as unknown as T;

    case 'ingest_sample':
      return sampleBook(args.id as string) as unknown as T;

    case 'template_catalog':
      return TEMPLATE_CATALOG as unknown as T;

    case 'category_catalog':
      return CATEGORY_CATALOG as unknown as T;

    case 'build_from_input':
    case 'build_from_ast': {
      const opts = args.options as BuildOptions;
      const ast = cmd === 'build_from_ast' ? (args.ast as BookAst) : sampleBook(args.input as string);
      return fakeReport(ast, opts) as unknown as T;
    }

    case 'plan_assets':
      return fakeAssets(args.tier as string, args.chapters as number, args.commercial as boolean) as unknown as T;

    case 'visual_preview': {
      const title = (args.title as string) || '山海异闻录';
      const palette = (args.palette as number) ?? 0;
      const c = paletteColors(palette);
      const preview: VisualPreviewDto = {
        sheet: {
          name: 'deterministic-serif',
          background: c.bg,
          foreground: c.fg,
          accent: c.accent,
          display_family: "'Noto Serif SC',serif",
          body_family: "'Noto Serif SC',serif",
          motif: 'landscape',
          line_weight: 1.0,
          density: 0.4,
        },
        cover_svg: coverSvg(title, palette),
        volume_opening_svg: openingSvg(palette),
        chapter_banner_svg: bannerSvg('第一章', palette),
      };
      return preview as unknown as T;
    }

    case 'preflight':
      return computePreflight(args.ast as BookAst, args.options as BuildOptions) as unknown as T;

    case 'diff_text':
      return diffText(args.original as string, args.revised as string) as unknown as T;

    case 'render_preview_html':
      return mockPreviewHtml(args.ast as BookAst, args.options as BuildOptions) as unknown as T;

    case 'proofread_text':
      return mockProofread(args.ast as BookAst, args.options as import('./types').ProofreadOptions) as unknown as T;

    case 'apply_proof_patches':
      return mockApplyPatches(args.ast as BookAst, args.patches as import('./types').PatchApplyInput[]) as unknown as T;

    case 'preflight_auto_fix':
      return mockAutoFix(args.ast as BookAst, args.options as BuildOptions) as unknown as T;

    case 'search_replace':
      return mockSearchReplace(args.ast as BookAst, args.request as import('./types').SearchRequest) as unknown as T;

    case 'a11y_report': {
      const ast = args.ast as BookAst;
      const report: import('./types').A11yReport = {
        standard: 'EAA (EU 2019/882) / WCAG 2.1 AA',
        checks: [
          { id: 'doc.lang', label: '文档语言', status: ast.language ? 'pass' : 'fail', detail: ast.language ?? '未声明语言' },
          { id: 'doc.title', label: '书名 / 文档标题', status: ast.title ? 'pass' : 'fail', detail: ast.title },
          { id: 'structure.chapters', label: '章节结构', status: ast.chapters.length ? 'pass' : 'fail', detail: `${ast.chapters.length} 章 / ${ast.total_blocks} 块` },
        ],
        contrast: [],
        passed: ast.title && ast.language && ast.chapters.length ? 3 : 1,
        warnings: 0,
        failures: ast.title && ast.language && ast.chapters.length ? 0 : 2,
        compliant: !!(ast.title && ast.language && ast.chapters.length),
      };
      const markdown = `# 无障碍合规报告 · ${ast.title}\n\n- 标准：${report.standard}\n- 结论：${report.compliant ? '通过（无阻断项）' : '未通过'}\n\n> 浏览器 mock 预览；桌面端由 Rust 规则引擎生成。\n`;
      return { report, markdown } as unknown as T;
    }

    case 'export_review_package': {
      const ast = args.ast as BookAst;
      return `<!DOCTYPE html><html lang="zh-CN"><head><meta charset="utf-8"><title>审阅交付包 · ${ast.title}</title></head><body><h1>${ast.title}</h1><p>审阅交付包（浏览器 mock 预览；桌面端包含精校批注对比）</p></body></html>` as unknown as T;
    }

    case 'book_bi':
      return mockBookBi(args.ast as BookAst) as unknown as T;

    case 'structure_edit':
      return mockStructureEdit(args.ast as BookAst, args.op as import('./types').StructureOp) as unknown as T;

    default:
      throw new Error(`未知 mock 命令：${cmd}`);
  }
}

function fakeReport(ast: BookAst, opts: BuildOptions): BuildReportDto {
  const slug = ast.title.replace(/[\\/:*?"<>|]/g, '_') || '未命名';
  const epub = opts.formats.includes('epub') ? `${opts.out_dir}/${slug}.epub` : undefined;
  const pdf = opts.formats.includes('pdf') ? `${opts.out_dir}/${slug}.pdf` : undefined;
  return {
    book_title: ast.title,
    chapters: ast.chapters.length,
    blocks: ast.total_blocks,
    cache_hit: false,
    changed_chapters: ast.chapters.length,
    cover: opts.emit_artwork ? `${opts.out_dir}/cover.svg` : undefined,
    artworks: opts.emit_artwork
      ? [
          `${opts.out_dir}/volume-opening.svg`,
          ...ast.chapters.map((_, i) => `${opts.out_dir}/banner-${String(i + 1).padStart(3, '0')}.svg`),
          `${opts.out_dir}/divider-1.svg`,
          `${opts.out_dir}/endpiece-1.svg`,
        ]
      : [],
    cost_tier: opts.cost_tier,
    estimated_cost_micros: opts.cost_tier === 'L2' ? 120000 : 0,
    epub,
    pdf,
    elapsed_ms: 74,
  };
}

function fakeAssets(tier: string, chapters: number, commercial: boolean): AssetsReportDto {
  const slots = ['cover', 'volume-opening', 'chapter-banner', 'scene-divider', 'endpiece'];
  const perSlotCost = tier === 'L2' ? 24000 : 0;
  const plans = slots.map((slot) => ({
    slot,
    mode: tier === 'L0' ? 'procedural' : tier === 'L1' ? 'curated' : 'ai',
    est_cost_micros: perSlotCost,
  }));
  const museum = [
    { id: 'met.70033', title: 'Landscape with Waves (The Met 70033)', provider: 'met', license: 'CC0', tags: ['山水', '水墨'] },
    { id: 'met.54400', title: 'Woodblock Study (The Met 54400)', provider: 'met', license: 'CC0', tags: ['版画'] },
    { id: 'met.342932', title: 'Architectural Drawing (The Met 342932)', provider: 'met', license: 'CC0', tags: ['建筑'] },
    { id: 'cma.1978.49', title: 'Classical Painting (CMA 1978.49)', provider: 'cma', license: 'CC0', tags: ['花卉'] },
    { id: 'aic.24645', title: 'Under the Wave off Kanagawa (AIC 24645)', provider: 'aic', license: 'CC0', tags: ['水波'] },
    { id: 'getty.84.XM.695.22', title: 'The Hand of Man (Getty 84.XM.695.22)', provider: 'getty', license: 'CC0', tags: ['摄影'] },
  ];
  const fonts = [
    { number: 1, id: 'noto-serif-cjk-sc', family: 'Noto Serif CJK SC', chinese_name: '思源宋体', group: '中文宋体 / 衬线', plan: 'builtin', state: 'verified', license: 'OFL-1.1' },
    { number: 9, id: 'noto-sans-cjk-sc', family: 'Noto Sans CJK SC', chinese_name: '思源黑体', group: '中文黑体 / 无衬线', plan: 'builtin', state: 'verified', license: 'OFL-1.1' },
    { number: 15, id: 'lxgw-wenkai', family: 'LXGW WenKai', chinese_name: '霞鹜文楷', group: '中文楷体 / 手写 / 书信体', plan: 'builtin', state: 'verified', license: 'OFL-1.1' },
  ];
  const official_sources = [
    { id: 'chinese-patterns', name: 'chinese-patterns', group: 'pattern_procedural', url: 'https://github.com/enhaopang-dot/chinese-patterns', license: 'MIT', commercial_ok: true, delivery: 'builtin', description: '东方传统纹样 SVG (78个)' },
    { id: 'chinese-traditional-patterns', name: 'chinese-traditional-patterns (Wényàng)', group: 'pattern_procedural', url: 'https://github.com/dososo/chinese-traditional-patterns', license: 'CC BY-NC 4.0', commercial_ok: false, delivery: 'registry_sync', description: '高清传统纹样 (强制标非商用)' },
    { id: 'met-open-access', name: 'The Met Open Access', group: 'illustration_museum', url: 'https://github.com/metmuseum/openaccess', license: 'CC0 1.0', commercial_ok: true, delivery: 'registry_sync', description: '大都会博物馆馆藏 (47万+)' },
  ];
  return {
    tier,
    notes: tier === 'L0' ? '全程序化，零外部依赖' : tier === 'L1' ? 'CC0 典藏优先，成本为零' : 'AI 生成，成本最高',
    total_cost_micros: perSlotCost * slots.length * Math.max(1, Math.ceil(chapters / 10)),
    plans,
    allowed: commercial ? 4 : 7,
    isolated: commercial ? 3 : 0,
    isolated_ids: commercial ? ['font.kaiti-hand', 'vec.han-border'] : [],
    museum,
    curated_count: 6,
    fonts,
    official_sources,
    library_count: 0,
  };
}

// 浏览器 mock 版书稿体检 BI（与 abf-bi 同口径的简化统计）。
function mockBookBi(ast: BookAst): import('./types').BookBiReport {
  const isEnd = (c: string) => '。！？!?；;…'.includes(c);
  const sentences = (t: string) => {
    const n = Array.from(t).filter(isEnd).length;
    return n === 0 && t.trim() ? 1 : n;
  };
  const quoted = (t: string) => {
    let depth = 0;
    let n = 0;
    for (const c of Array.from(t)) {
      if ('「『“'.includes(c)) depth++;
      else if ('」』”'.includes(c)) { if (depth > 0) depth--; }
      else if (c === '"') { if (depth > 0) depth--; else depth++; }
      else if (depth > 0) n++;
    }
    return n;
  };
  const readability = (avg: number) => Math.max(0, Math.min(100, Math.round(100 - Math.max(0, avg - 8) * 2.5)));
  let totalSentenceChars = 0;
  let totalSentences = 0;
  const chapters = ast.chapters.map((ch, index) => {
    let chars = 0;
    let paragraphs = 0;
    let dialogueChars = 0;
    let sents = 0;
    let sentenceChars = 0;
    let headings = 0;
    for (const b of ch.blocks) {
      const n = Array.from(b.text).length;
      chars += n;
      if (b.kind === 'heading') { headings++; continue; }
      if (b.kind === 'separator') continue;
      paragraphs++;
      if (b.kind === 'dialogue') dialogueChars += n;
      else if (b.kind === 'paragraph') dialogueChars += quoted(b.text);
      const count = sentences(b.text);
      if (count > 0) {
        sentenceChars += n;
        sents += count;
      }
    }
    totalSentenceChars += sentenceChars;
    totalSentences += sents;
    // Same sentence-scored body scope as native; raw character counts stay separate.
    const avg = sents > 0 ? sentenceChars / sents : 0;
    return {
      index,
      title: ch.title,
      chars,
      paragraphs,
      dialogue_ratio: chars > 0 ? dialogueChars / chars : 0,
      avg_sentence_len: Math.round(avg * 10) / 10,
      readability: readability(avg),
      headings,
    };
  });
  const totalChars = chapters.reduce((s, c) => s + c.chars, 0);
  const overallAvg = totalSentences > 0 ? totalSentenceChars / totalSentences : 0;
  const dialogueChars = ast.chapters.reduce(
    (s, ch) => s + ch.blocks.reduce((x, b) => x + (b.kind === 'dialogue' ? Array.from(b.text).length : b.kind === 'paragraph' ? quoted(b.text) : 0), 0),
    0,
  );
  const max = Math.max(1, ...chapters.map((c) => c.chars));
  const min = Math.max(1, Math.min(...chapters.map((c) => c.chars)));
  const rhythm = chapters.length >= 2 ? (max / min > 3 ? '篇幅失衡' : max / min < 1.4 ? '节奏均衡' : '节奏平稳') : '节奏平稳';
  return {
    title: ast.title,
    chapters,
    total_chars: totalChars,
    total_paragraphs: chapters.reduce((s, c) => s + c.paragraphs, 0),
    dialogue_ratio: totalChars > 0 ? Math.round((dialogueChars / totalChars) * 1000) / 1000 : 0,
    readability: readability(overallAvg),
    rhythm,
    repeated_paragraphs: [],
    suggestions: [],
  };
}

// 浏览器 mock 版结构编辑（与 studio_core::structure_edit 同语义）。
import { validateRenameEntries } from './core/batchOutlineRename';

function mockStructureEdit(ast: BookAst, op: import('./types').StructureOp): BookAst {
  const next: BookAst = JSON.parse(JSON.stringify(ast)) as BookAst;
  const chapters = next.chapters;
  const n = chapters.length;
  if (op.kind === 'move') {
    if (op.from >= n || op.to >= n || op.from < 0 || op.to < 0) throw new Error(`章节索引越界：from=${op.from} to=${op.to}（共 ${n} 章）`);
    if (op.from !== op.to) {
      const [ch] = chapters.splice(op.from, 1);
      chapters.splice(op.to, 0, ch);
    }
  } else if (op.kind === 'reorder') {
    chapters.splice(0, chapters.length, ...orderedChapters(chapters, op.chapter_ids));
  } else if (op.kind === 'merge') {
    if (op.index + 1 >= n) throw new Error('最后一章没有可合并的下一章');
    const tail = chapters.splice(op.index + 1, 1)[0];
    chapters[op.index].blocks = [...chapters[op.index].blocks, ...tail.blocks];
  } else if (op.kind === 'split') {
    if (op.index >= n) throw new Error(`章节索引越界：${op.index}（共 ${n} 章）`);
    const blocks = chapters[op.index].blocks;
    if (op.at_block <= 0 || op.at_block >= blocks.length) throw new Error(`拆分位置无效：${op.at_block}`);
    const tail = blocks.splice(op.at_block);
    const baseId = chapters[op.index].id;
    let id = `${baseId}b`;
    let k = 2;
    while (chapters.some((c) => c.id === id)) { id = `${baseId}b${k}`; k += 1; }
    chapters.splice(op.index + 1, 0, { id, title: `${chapters[op.index].title}（续）`, blocks: tail, word_count: 0 });
  } else if (op.kind === 'rename_batch') {
    validateRenameEntries(chapters, op.entries);
    const proposed = new Map(op.entries.map(row => [row.chapter_id, row.title]));
    for (const chapter of chapters) if (proposed.has(chapter.id)) chapter.title = proposed.get(chapter.id)!;
  } else if (op.kind === 'rename') {
    if (op.index >= n) throw new Error(`章节索引越界：${op.index}`);
    const title = op.title.trim();
    if (!title) throw new Error('章节标题不能为空');
    chapters[op.index].title = title;
  }
  for (const ch of chapters) ch.word_count = ch.blocks.reduce((s, b) => s + Array.from(b.text).length, 0);
  next.total_blocks = chapters.reduce((s, c) => s + c.blocks.length, 0);
  next.word_count = chapters.reduce((s, c) => s + c.word_count, 0);
  return next;
}
