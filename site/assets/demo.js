// The demo lives in this page's memory. Note text is always inserted as text.
(() => {
  "use strict";
  const demo = document.querySelector(".demo");
  const find = selector => demo.querySelector(selector);
  const editor = find("textarea");
  const reading = find("#reading");
  const map = find("#map");
  const search = find("input");
  const confirmReset = find("dialog");
  const notes = new Map();
  let active;
  let mode;

  function element(tag, text) {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function noteButton(name) {
    const button = element("button");
    button.type = "button";
    button.title = name;
    button.append(element("span", name));
    button.setAttribute("aria-pressed", String(name === active));
    button.addEventListener("click", () => openNote(name));
    return button;
  }

  function explore() {
    const files = find("#files");
    const query = search.value.toLowerCase();
    files.replaceChildren();
    for (const [name, text] of notes) {
      if (!(name + "\n" + text).toLowerCase().includes(query)) continue;
      const button = noteButton(name);
      const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      icon.setAttribute("viewBox", "0 0 24 24");
      icon.setAttribute("aria-hidden", "true");
      const path = document.createElementNS(icon.namespaceURI, "path");
      path.setAttribute("d", "M14 3H5v18h14V8ZM14 3v5h5");
      icon.append(path);
      button.prepend(icon);
      files.append(button);
    }
    if (!files.childElementCount) files.textContent = "No matches";
  }

  function count() {
    const words = editor.value.match(/\S+/g)?.length || 0;
    find("#note-count").textContent = notes.size + (notes.size === 1 ? " note" : " notes");
    find("#word-count").textContent = words + (words === 1 ? " word" : " words");
    find("#chars").textContent = Array.from(editor.value).length + " characters";
  }

  function inline(target, line) {
    const tokens = /\[\[([^\]\n]{1,100})\]\]|\*\*([^*\n]+)\*\*|\x60([^\x60\n]+)\x60|\*([^*\n]+)\*|#[\p{L}\d_-]+/gu;
    let start = 0;
    for (const token of line.matchAll(tokens)) {
      target.append(line.slice(start, token.index));
      const [, link, bold, code, italic] = token;
      if (link && link.split("|")[0].trim()) {
        const [name, label] = link.split("|");
        const button = element("button", label || name);
        button.type = "button";
        button.addEventListener("click", () => openNote(name.trim(), true));
        target.append(button);
      } else if (bold) target.append(element("strong", bold));
      else if (code) target.append(element("code", code));
      else if (italic) target.append(element("em", italic));
      else {
        const tag = element("span", token[0]);
        tag.className = "tag";
        target.append(tag);
      }
      start = token.index + token[0].length;
    }
    target.append(line.slice(start));
  }

  function render() {
    reading.replaceChildren();
    let list;
    const lines = editor.value.split("\n");
    for (const [index, line] of lines.entries()) {
      if (/^[-*] /.test(line)) {
        if (!list) {
          list = element("ul");
          reading.append(list);
        }
        const item = element("li");
        const task = line.match(/^[-*] \[([ xX])\] (.*)$/);
        if (task) {
          const label = element("label");
          const box = element("input");
          box.type = "checkbox";
          box.checked = task[1] !== " ";
          box.addEventListener("change", () => {
            lines[index] = "- [" + (box.checked ? "x" : " ") + "] " + task[2];
            editor.value = lines.join("\n");
            change();
          });
          label.append(box, " ");
          inline(label, task[2]);
          item.append(label);
        } else inline(item, line.slice(2));
        list.append(item);
        continue;
      }
      list = null;
      if (!line.trim()) continue;
      const heading = line.match(/^(#{1,6}) (.*)$/);
      const block = element(heading ? "h" + heading[1].length : line.startsWith("> ") ? "blockquote" : "p");
      inline(block, heading ? heading[2] : line.replace(/^> /, ""));
      reading.append(block);
    }
    if (!reading.childElementCount) reading.textContent = "Start typing in Edit to preview this note.";
    reading.scrollTop = 0;
  }

  function graph() {
    map.replaceChildren();
    map.classList.toggle("dense", notes.size > 7);
    const points = new Map();
    const edges = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    edges.setAttribute("aria-hidden", "true");
    if (notes.size <= 7) map.append(edges);
    const others = [...notes.keys()].filter(name => name !== active);
    points.set(active, [50, 50]);
    others.forEach((name, i) => {
      const angle = 2 * Math.PI * i / others.length - Math.PI / 2;
      points.set(name, [50 + 33 * Math.cos(angle), 50 + 36 * Math.sin(angle)]);
    });
    for (const [name, [x, y]] of points) {
      const links = new Set();
      for (const link of notes.get(name).matchAll(/\[\[([^\]\n|]+)(?:\|[^\]\n]*)?\]\]/g)) {
        const other = points.get(link[1].trim());
        if (!other) continue;
        if (notes.size > 7) {
          links.add(link[1].trim());
          continue;
        }
        const line = document.createElementNS(edges.namespaceURI, "line");
        line.setAttribute("x1", x + "%");
        line.setAttribute("y1", y + "%");
        line.setAttribute("x2", other[0] + "%");
        line.setAttribute("y2", other[1] + "%");
        edges.append(line);
      }
      const node = noteButton(name);
      if (notes.size > 7) {
        const row = element("div");
        row.append(node);
        if (links.size) row.append(" → ", [...links].join(", "));
        map.append(row);
        continue;
      }
      node.style.left = x + "%";
      node.style.top = y + "%";
      map.append(node);
    }
  }

  function view(next) {
    mode = next;
    editor.hidden = mode !== "edit";
    reading.hidden = mode !== "preview";
    map.hidden = mode !== "graph";
    for (const key of ["edit", "preview", "graph"]) {
      find("#" + key).setAttribute("aria-pressed", String(key === mode));
    }
    if (mode === "graph") graph();
    if (mode === "preview") render();
  }

  function openNote(name, focus = true) {
    if (!notes.has(name)) notes.set(name, "");
    active = name;
    editor.value = notes.get(name);
    editor.scrollTop = 0;
    view("edit");
    const tabs = find("#tabs");
    tabs.replaceChildren(...Array.from(notes.keys(), noteButton));
    const selected = tabs.querySelector('[aria-pressed="true"]');
    if (selected.offsetLeft < tabs.scrollLeft || selected.offsetLeft + selected.offsetWidth > tabs.scrollLeft + tabs.clientWidth)
      tabs.scrollLeft = selected.offsetLeft;
    explore();
    count();
    if (focus) editor.focus({preventScroll: true});
  }

  function reset() {
    notes.clear();
    notes.set("Welcome", "# Welcome to NoteWiz\n\nClick here and start writing. Try **bold** or *italics*, then open Preview.\n\n## Connect your thoughts\n\nFollow [[Ideas]] in Preview or open the graph.\n\n- [ ] Write a daily note\n- [ ] Add a topic like #reading\n- [ ] Start a new project");
    notes.set("Ideas", "# Ideas\n\nWhat would I like to learn this year?\n\n- [ ] Find a sunny spot for [[Garden]]\n- [ ] Keep a log of what works\n\nReturn to [[Welcome]].");
    notes.set("Garden", "# Garden\n\n> Start with a single pot of herbs.\n\n- [x] Pick a sunny window\n- [ ] Plant basil and mint\n\nMore [[Ideas]] for spring.");
    search.value = "";
    openNote("Welcome", false);
  }

  function change() {
    notes.set(active, editor.value);
    count();
    if (search.value) explore();
  }

  editor.addEventListener("input", change);
  editor.addEventListener("keydown", event => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "e") {
      event.preventDefault();
      view("preview");
      reading.focus({preventScroll: true});
    }
  });
  reading.addEventListener("keydown", event => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "e") {
      event.preventDefault();
      view("edit");
      editor.focus({preventScroll: true});
    }
  });
  search.addEventListener("input", explore);
  find("#edit").addEventListener("click", () => {
    view("edit");
    editor.focus({preventScroll: true});
  });
  find("#preview").addEventListener("click", () => view("preview"));
  find("#graph").addEventListener("click", () => view(mode === "graph" ? "edit" : "graph"));
  find("#new-note").addEventListener("click", () => {
    let n = 1;
    while (notes.has("Untitled " + n)) n++;
    search.value = "";
    openNote("Untitled " + n);
  });
  find("#today").addEventListener("click", () => {
    const now = new Date();
    const date = new Intl.DateTimeFormat("sv-SE").format(now);
    if (!notes.has(date)) notes.set(date, "# " + date + "\n\n");
    openNote(date);
    editor.setSelectionRange(editor.value.length, editor.value.length);
  });
  find("#reset").addEventListener("click", () => {
    confirmReset.returnValue = "";
    confirmReset.showModal();
  });
  confirmReset.addEventListener("close", () => {
    if (confirmReset.returnValue === "reset") reset();
  });
  window.addEventListener("pageshow", event => {
    if (event.persisted) reset();
  });
  demo.hidden = false;
  reset();
})();
