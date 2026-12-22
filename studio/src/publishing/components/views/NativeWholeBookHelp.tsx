import { isTauri } from '../../ipc';

export function NativeWholeBookHelp({ lang }: { lang: 'zh' | 'en' }) {
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  return <details className="glass-card" aria-label={t('本地整书预览', 'Local whole-book preview')} style={{ marginTop: 16, padding: 14 }}>
    <summary>{t('如何审阅本地整书预览包', 'How to review a local whole-book bundle')}</summary>
    {isTauri() ? <>
      <p>{t(
        '此功能仅适用于支持它的 Windows x64 桌面版。使 Studio 窗口处于活动状态，再按 Alt+Space 打开 Windows 窗口系统菜单；如果菜单中有「审阅整书预览包…」，请选择它。',
        'On a supported Windows x64 desktop build, focus the Studio window and press Alt+Space to open its Windows system menu. If “审阅整书预览包…” is listed, select it.',
      )}</p>
      <ol>
        <li>{t('选择包含以下两个文件的本地文件夹：', 'Select the local folder containing: ')}
          <code>manuscript.md</code>{' / '}<code>edition.json</code>{t('。', '.')}
        </li>
        <li>{t('核对版式、章节和校验码。确认后只在内存生成 EPUB，不会自动保存、打开或发布。',
          'Review the style, chapters and verification code. Confirming creates the EPUB in memory only; it does not save, open or publish it.')}</li>
        <li>{t('要保留副本，请另行选择保存并确认新位置。不会覆盖已有文件。',
          'To keep a copy, choose to save it and confirm a new destination separately. Existing files are not overwritten.')}</li>
      </ol>
      <p>{t('月下梅插图是可选项，默认关闭。如有已核验的专用 JPEG，包内文件名为：',
        'Moon Plum artwork is optional and off by default. If you have the approved JPEG, its bundle filename is: ')} <code>half-title-moon-plum.jpg</code>.</p>
    </> : <p>{t('网页版无法审阅本地整书包。请使用支持该功能的 Windows x64 桌面版。',
      'Local whole-book review is unavailable in the browser. Use a supported Windows x64 desktop build.')}</p>}
  </details>;
}
