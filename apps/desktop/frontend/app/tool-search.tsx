"use client";

import { useEffect, useRef, useState } from "react";
import { Icon } from "./studio-icon";
import type { StudioTool } from "./studio-tools";

type Props = { items: StudioTool[]; disabled: boolean; onChoose: (tool: StudioTool) => void };

export default function ToolSearch({ items, disabled, onChoose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const phrase = query.toLowerCase().trim();
  const words = phrase.split(/\s+/);
  function priority(item: StudioTool) {
    const name = item.name.toLowerCase();
    if (name === phrase) return 0;
    if (name.startsWith(phrase)) return 1;
    if (words.every((word) => name.includes(word))) return 2;
    return 3;
  }
  const matches = items.filter((item) => words.every((word) =>
    `${item.name} ${item.group} ${item.description}`.toLowerCase().includes(word)))
    .sort((first, second) => priority(first) - priority(second));
  const selected = matches[index] ?? matches[0];

  function open() {
    if (!dialog.current || dialog.current.open) return;
    setQuery("");
    setIndex(0);
    dialog.current.showModal();
    field.current?.focus();
  }

  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if (disabled || event.repeat || event.altKey || !(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "k") return;
      event.preventDefault();
      open();
    }
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  }, [disabled]);

  function choose(item: StudioTool) {
    dialog.current?.close();
    onChoose(item);
  }

  function highlight(next: number) {
    setIndex(next);
    document.getElementById(`search-${matches[next].id}`)?.scrollIntoView({ block: "nearest" });
  }

  return <>
    <button className="search-launch" disabled={disabled} aria-haspopup="dialog" aria-keyshortcuts="Control+K Meta+K" onClick={open}><Icon name="search" size={15} /><span>Find a tool</span><kbd>Ctrl K</kbd></button>
    <dialog ref={dialog} className="search-dialog" aria-labelledby="search-title" onClick={(event) => {
      if (event.target === dialog.current) {
        const rect = dialog.current.getBoundingClientRect();
        if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) dialog.current.close();
      }
    }}>
      <div className="search-title"><h2 id="search-title">Find a tool</h2><button className="icon-button" aria-label="Close search" onClick={() => dialog.current?.close()}><Icon name="close" size={17} /></button></div>
      <div className="search-field"><Icon name="search" /><input ref={field} role="combobox" aria-label="Search tools" aria-autocomplete="list" aria-expanded="true" aria-controls="search-matches" aria-activedescendant={selected ? `search-${selected.id}` : undefined}
        placeholder="Search by tool or task…" value={query} onChange={(event) => { setQuery(event.target.value); setIndex(0); }}
        onKeyDown={(event) => {
          if (!matches.length || event.nativeEvent.isComposing) return;
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            highlight((matches.indexOf(selected) + (event.key === "ArrowDown" ? 1 : -1) + matches.length) % matches.length);
          } else if (event.key === "Enter") {
            event.preventDefault();
            choose(selected);
          }
        }} /></div>
      <ul role="listbox" id="search-matches" aria-label="Matching tools">{matches.map((item) => <li key={item.id} id={`search-${item.id}`} role="option" aria-selected={item === selected} onClick={() => choose(item)}>
        <span className={`tool-icon tone-${item.group.split(" ")[0].toLowerCase()}`}><Icon name={item.id} size={17} /></span>
        <span className="match-name">{item.name}</span><span className="match-group">{item.group}</span>
      </li>)}</ul>
      {!matches.length && <p className="no-matches">No matching tools. Try a different word.</p>}
      <footer><span><kbd>↑</kbd> <kbd>↓</kbd> Navigate</span><span><kbd>Enter</kbd> Open</span><span><kbd>Esc</kbd> Close</span></footer>
    </dialog>
  </>;
}
