import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';

export type StudioCommand = { id: string; label: string; keywords: string; run: () => void };
function editable(target: EventTarget | null) {
  return target instanceof Element &&
    !!target.closest('input, textarea, select, [role="textbox"], [contenteditable]:not([contenteditable="false"])');
}

export function StudioCommandPalette({ commands }: { commands: readonly StudioCommand[] }) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [index, setIndex] = useState(0);
  const trigger = useRef<HTMLButtonElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const listId = useId();
  const hasCommands = commands.length > 0;
  const terms = query.normalize('NFKC').toLowerCase().trim().split(/\s+/).filter(Boolean);
  const visible = commands.filter(command => {
    const subject = (command.label + ' ' + command.keywords).normalize('NFKC').toLowerCase();
    return terms.every(term => subject.includes(term));
  });
  const selected = visible[Math.min(index, visible.length - 1)];
  const optionId = (command: StudioCommand) => listId + '-' + command.id;

  function openPalette() { setQuery(''); setIndex(0); setOpen(true); }
  function dismiss() { setOpen(false); trigger.current?.focus(); }
  function choose(command: StudioCommand) {
    if (!commands.includes(command)) return;
    setOpen(false);
    command.run();
  }

  useEffect(() => {
    if (!hasCommands) return;
    function shortcut(event: globalThis.KeyboardEvent) {
      if (event.defaultPrevented || event.isComposing || event.repeat || event.altKey || event.shiftKey ||
          !(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== 'k' ||
          editable(event.target) || editable(document.activeElement)) return;
      event.preventDefault();
      openPalette();
    }
    window.addEventListener('keydown', shortcut);
    return () => window.removeEventListener('keydown', shortcut);
  }, [hasCommands]);
  useLayoutEffect(() => {
    if (open) input.current?.focus();
  }, [open]);

  function onKey(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing) return;
    const current = selected ? visible.indexOf(selected) : -1;
    if (event.key === 'Escape') {
      event.preventDefault(); event.stopPropagation(); dismiss(); return;
    }
    if (!visible.length) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      setIndex((current + (event.key === 'ArrowDown' ? 1 : -1) + visible.length) % visible.length);
    } else if (event.key === 'Enter' && selected) {
      event.preventDefault(); choose(selected);
    }
  }

  if (!hasCommands) return null;
  return <div className="abf-command-palette">
    <button type="button" className="abf-btn tiny" ref={trigger}
      aria-keyshortcuts="Control+K Meta+K" aria-expanded={open} onClick={() => open ? dismiss() : openPalette()}>
      命令面板
    </button>
    {open && <section className="abf-panel" aria-label="Studio 命令面板">
      <label>查找命令 <input ref={input} value={query} maxLength={80} role="combobox"
        aria-expanded="true" aria-autocomplete="list" aria-controls={listId}
        aria-activedescendant={selected ? optionId(selected) : undefined}
        onChange={event => { setQuery(event.currentTarget.value); setIndex(0); }} onKeyDown={onKey} /></label>
      <ul id={listId} role="listbox" aria-label="可用 Studio 命令">
        {visible.map(command => <li key={command.id} id={optionId(command)} role="option"
          aria-selected={command === selected} style={{ cursor: 'pointer', fontWeight: command === selected ? 700 : undefined,
            outline: command === selected ? '1px solid currentColor' : undefined }} onMouseDown={event => event.preventDefault()} onClick={() => choose(command)}>
          {command.label}
        </li>)}
      </ul>
      {!visible.length && <p role="status">没有可用命令。</p>}
      <p className="abf-hint">↑ / ↓ 选择，Enter 打开，Esc 返回。</p>
    </section>}
  </div>;
}
