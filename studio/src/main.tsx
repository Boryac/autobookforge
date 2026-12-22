import React, { useState } from 'react';
import { createRoot } from 'react-dom/client';
import { App as Preparation } from './App';
import { StudioProvider as PreparationProvider } from './state/store';
import { App as Publishing } from './publishing/App';
import { StudioProvider as PublishingProvider } from './publishing/state/store';
import { WindowControls } from './publishing/components/WindowControls';
import preparationCss from './styles.css?inline';
import publishingCss from './publishing/styles.css?inline';

function Workspaces() {
  const [publishing, setPublishing] = useState(true);
  function switchWorkspace() {
    if (window.confirm('两个工作台的书稿独立。切换会关闭当前面板，请先保存未完成的编辑。继续切换？')) {
      setPublishing(current => !current);
    }
  }

  return (
    <PublishingProvider>
      <PreparationProvider>
        <style>{publishing ? publishingCss : preparationCss}</style>
        {publishing ? <Publishing onPrepare={switchWorkspace} /> : (
          <>
            <Preparation onPublish={switchWorkspace} />
            <WindowControls />
          </>
        )}
      </PreparationProvider>
    </PublishingProvider>
  );
}

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <Workspaces />
  </React.StrictMode>,
);
