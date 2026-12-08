(function () {
  "use strict";
  const $ = (id) => document.getElementById(id);
  const SVG_NS = "http://www.w3.org/2000/svg";
  const state = {
    app: null, spaces: [], space: "", overview: null,
    tab: "chat", chat: "", messages: [], tag: "", sort: "recent", collapsed: {}, selected: "",
  };
  const iconPaths = {
    file: "M7 3.5h6.5L18 8v12.5H7z M13.5 3.5V8H18",
    mail: "M4 6.5h16v11H4z M4.5 7.5l7.5 6 7.5-6",
    event: "M5 6h14v13.5H5z M5 10h14 M9 4v4 M15 4v4",
    folder: "M3.5 7h6l2 2.2H20.5V19H3.5z",
    chat: "M5 5.5h14v10H10l-4.5 3.5v-3.5H5z",
    note: "M6 4h12v16H6z M9 9h6 M9 13h6 M9 17h3",
    plus: "M12 5v14M5 12h14",
    check: "M5 12.5l4.5 4.5L19 7.5",
    chevron: "M7 10l5 5 5-5",
    trash: "M5 7h14 M9 7V4.5h6V7 M7 7l1 12.5h8L17 7",
    tag: "M4 4h8l8 8-8 8-8-8z M8.5 8.5h.01",
  };
  const kinds = ["file", "mail", "event"];
  const kindLabels = { file: "Files", mail: "Emails", event: "Events" };
  const kindNames = { file: "File", mail: "Email", event: "Event" };
  const promptIdeas = ["Summarize this workspace", "Find tasks and dates", "Draft an email"];
  let noticeTimer;
  let searchTimer;

  function node(tag, text, className) {
    const el = document.createElement(tag);
    if (text !== undefined) el.textContent = text;
    if (className) el.className = className;
    return el;
  }
  function icon(name, className) {
    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("class", `ic${className ? ` ${className}` : ""}`);
    const path = document.createElementNS(SVG_NS, "path");
    path.setAttribute("d", iconPaths[name] || iconPaths.file);
    svg.append(path);
    return svg;
  }
  function kindIcon(kind) {
    const wrap = node("span", undefined, `kind-icon ${kind}`);
    wrap.append(icon(kind));
    return wrap;
  }
  function button(text, className, action) {
    const el = node("button", text, className);
    el.type = "button";
    el.addEventListener("click", action);
    return el;
  }
  function iconButton(name, label, action) {
    const el = button("", "icon-btn", action);
    el.title = label;
    el.setAttribute("aria-label", label);
    el.append(icon(name));
    return el;
  }
  function notice(text, error) {
    const el = $("notice");
    el.textContent = text;
    el.className = `notice show${error ? " error" : ""}`;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => { el.className = "notice"; }, 3200);
  }
  function showError(error) {
    notice(error && error.message ? error.message : String(error), true);
  }
  async function call(name, args) {
    return YuOsApp.call(`workspace.${name}`, args || {});
  }
  function empty(text) {
    return node("div", text, "empty-state");
  }
  function formatDate(value, options) {
    const date = new Date(value);
    return Number.isNaN(date.getTime()) ? "" : date.toLocaleString("en-US", options || { dateStyle: "medium" });
  }
  function fileSize(bytes) {
    if (!Number.isFinite(bytes) || bytes < 0) return "";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1048576) return `${Math.round(bytes / 1024)} KB`;
    return `${(bytes / 1048576).toFixed(1)} MB`;
  }
  function itemMeta(item) {
    if (item.kind === "mail") return item.meta.from || "";
    if (item.kind === "event") {
      return formatDate(item.meta.start, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });
    }
    const folder = item.ref.split("/").slice(-2, -1)[0] || "";
    return [fileSize(item.meta.size), folder].filter(Boolean).join(" in ");
  }
  function byRecent(a, b) { return b.added.localeCompare(a.added); }
  function tagList(tags, className) {
    const wrap = node("span", undefined, className);
    tags.forEach((tag) => wrap.append(node("span", tag, "tag")));
    return wrap;
  }
  function autosize() {
    const el = $("prompt");
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 140)}px`;
  }
  function askAbout(text) {
    $("prompt").value = text;
    autosize();
    $("prompt").focus();
  }

  function setMenu(open) {
    $("space-menu").hidden = !open;
    $("space-button").setAttribute("aria-expanded", String(open));
  }
  function renderSpaces() {
    const current = state.spaces.find((space) => space.id === state.space);
    $("space-label").textContent = current ? current.name : "Workspace";
    const menu = $("space-menu");
    menu.replaceChildren();
    state.spaces.forEach((space) => {
      const item = button("", `menu-item${space.id === state.space ? " current" : ""}`, async () => {
        setMenu(false);
        if (space.id === state.space) return;
        state.space = space.id;
        state.chat = "";
        state.messages = [];
        try { await refresh(); } catch (error) { showError(error); }
      });
      item.setAttribute("role", "menuitemradio");
      item.setAttribute("aria-checked", String(space.id === state.space));
      item.append(node("span", space.name, "menu-label"), icon("check", "menu-check"));
      menu.append(item);
    });
    menu.append(node("div", undefined, "menu-sep"));
    const create = button("", "menu-item", () => {
      setMenu(false);
      $("space-name").value = "";
      $("space-dialog").showModal();
    });
    create.setAttribute("role", "menuitem");
    create.append(icon("plus"), node("span", "New workspace", "menu-label"));
    const remove = button("", "menu-item danger", async () => {
      setMenu(false);
      if (!window.confirm("Archive this workspace? Its shared files stay in the OS and it can be restored from Workspace settings.")) return;
      try {
        await call("space_archive", { id: state.space });
        state.space = "";
        state.chat = "";
        state.messages = [];
        await refresh();
      } catch (error) { showError(error); }
    });
    remove.setAttribute("role", "menuitem");
    remove.disabled = state.spaces.length < 2;
    remove.append(icon("trash"), node("span", "Archive workspace", "menu-label"));
    menu.append(create, remove);
  }

  function setTab(tab) {
    state.tab = tab;
    document.querySelectorAll(".ptab").forEach((el) => {
      const active = el.dataset.tab === tab;
      el.classList.toggle("active", active);
      el.setAttribute("aria-selected", String(active));
    });
    $("chat-list").hidden = tab !== "chat";
    $("side-content").hidden = tab !== "content";
    $("side-notes").hidden = tab !== "notes";
  }
  function renderHeader() {
    const activeChat = state.overview?.chats.find((chat) => chat.id === state.chat);
    $("view-title").textContent = activeChat?.title || "New chat";
  }

  function renderSide() {
    if (!state.overview) return;
    $("chat-count").textContent = String(state.overview.chats.length);
    $("library-count").textContent = String(state.overview.items.length);
    $("note-count").textContent = String(state.overview.notes.length);
    const list = $("chat-list");
    list.replaceChildren();
    const create = node("div", undefined, "row action");
    const createMain = button("", "row-main", () => {
      state.chat = "";
      state.messages = [];
      renderHeader();
      renderSide();
      renderThread();
      $("prompt").focus();
    });
    createMain.append(icon("plus"), node("span", "New chat"));
    create.append(createMain);
    list.append(create);
    if (!state.overview.chats.length) list.append(empty("Conversations about this workspace appear here."));
    state.overview.chats.forEach((chat) => {
      const row = node("div", undefined, `row${state.chat === chat.id ? " selected" : ""}`);
      const main = button("", "row-main", async () => {
        state.chat = chat.id;
        try {
          state.messages = (await call("messages", { chat: chat.id })).messages;
          renderHeader();
          renderThread();
          renderSide();
        } catch (error) { showError(error); }
      });
      main.append(icon("chat"), node("span", chat.title));
      const actions = node("span", undefined, "row-actions");
      actions.append(iconButton("trash", `Delete chat: ${chat.title}`, async () => {
        if (!window.confirm("Delete this conversation and its messages?")) return;
        try {
          await call("chat_delete", { id: chat.id });
          if (state.chat === chat.id) { state.chat = ""; state.messages = []; }
          await refresh();
        } catch (error) { showError(error); }
      }));
      row.append(main, actions);
      list.append(row);
    });
  }

  function renderContent() {
    if (!state.overview) return;
    const query = $("content-search").value.trim().toLocaleLowerCase();
    const filters = $("tag-filters");
    filters.replaceChildren();
    filters.hidden = !state.overview.tags.length;
    filters.append(button("All", `chip${state.tag ? "" : " selected"}`, () => { state.tag = ""; renderContent(); }));
    state.overview.tags.forEach((tag) => {
      filters.append(button(tag, `chip${state.tag === tag ? " selected" : ""}`, () => {
        state.tag = state.tag === tag ? "" : tag;
        renderContent();
      }));
    });
    $("sort-label").textContent = state.sort === "name" ? "Name" : "Recent";
    const list = $("content-list");
    list.replaceChildren();
    kinds.forEach((kind) => {
      const items = state.overview.items
        .filter((item) => item.kind === kind
          && (!query || `${item.title} ${item.ref}`.toLocaleLowerCase().includes(query))
          && (!state.tag || item.tags.includes(state.tag)))
        .sort((a, b) => state.sort === "name" ? a.title.localeCompare(b.title, "en") : byRecent(a, b));
      if (!items.length) return;
      const open = !state.collapsed[kind];
      const head = button("", "group-head", () => { state.collapsed[kind] = open; renderContent(); });
      head.setAttribute("aria-expanded", String(open));
      head.append(icon("chevron"), node("span", kindLabels[kind]), node("span", String(items.length), "group-count"));
      list.append(head);
      if (!open) return;
      items.forEach((item) => {
        const row = node("div", undefined, `item${state.selected === item.id ? " selected" : ""}`);
        const main = button("", "item-main", () => selectItem(item.id));
        const text = node("span", undefined, "item-text");
        text.append(node("div", item.title, "item-title"), node("div", itemMeta(item), "item-meta"));
        main.append(kindIcon(kind), text);
        const actions = node("span", undefined, "row-actions");
        actions.append(
          iconButton("tag", `Edit tags: ${item.title}`, () => openTags(item.id, item.tags)),
          iconButton("trash", `Remove from workspace: ${item.title}`, () => removeItem(item.id)),
        );
        row.append(main, actions);
        list.append(row);
      });
    });
    if (!list.childElementCount) {
      list.append(empty(state.overview.items.length ? "Nothing matches these filters." : "Add files, emails, or events to build your library."));
    }
  }

  function renderNotes() {
    if (!state.overview) return;
    const list = $("side-notes");
    list.replaceChildren();
    const create = node("div", undefined, "row action");
    const createMain = button("", "row-main", () => editNote(null));
    createMain.append(icon("plus"), node("span", "New note"));
    create.append(createMain);
    list.append(create);
    state.overview.notes.forEach((note) => {
      const row = node("div", undefined, "item");
      const main = button("", "item-main", () => editNote(note));
      const text = node("span", undefined, "item-text");
      text.append(node("div", note.title, "note-title"), node("div", note.body, "note-preview"));
      main.append(kindIcon("note"), text);
      row.append(main);
      list.append(row);
    });
    if (!state.overview.notes.length) list.append(empty("Notes you write or save from chats appear here."));
  }

  function renderThread() {
    const thread = $("thread");
    thread.replaceChildren();
    if (!state.messages.length) {
      thread.append(renderBoard());
    } else {
      const conversation = node("div", undefined, "conversation");
      state.messages.forEach((message) => conversation.append(renderMessage(message)));
      thread.append(conversation);
      thread.scrollTop = thread.scrollHeight;
    }
    renderScope();
  }
  function renderMessage(message) {
    const row = node("article", undefined, `message ${message.role}`);
    const frame = node("div", undefined, "frame message-frame");
    if (message.pending) {
      frame.setAttribute("role", "status");
      frame.setAttribute("aria-label", "Working on a reply");
      frame.append(node("span", undefined, "dots"));
      frame.firstChild.append(node("i"), node("i"), node("i"));
    } else {
      frame.textContent = message.content;
    }
    row.append(frame);
    if (message.role === "assistant" && !message.pending) {
      const actions = node("div", undefined, "message-actions");
      const note = button("", "ghost", () => saveAnswerAsNote(message.content));
      note.append(icon("note"), document.createTextNode("Save as note"));
      const doc = button("", "ghost", () => openDocument(message.content));
      doc.append(icon("file"), document.createTextNode("Save as document"));
      actions.append(note, doc);
      row.append(actions);
    }
    return row;
  }
  function tileBadge(item) {
    if (item.kind === "file") return item.title.includes(".") ? item.title.split(".").pop().toUpperCase() : "";
    const value = item.kind === "mail" ? item.meta.date : item.meta.start;
    return formatDate(value, { month: "short", day: "numeric" });
  }
  function boardTile(item) {
    const selected = state.selected === item.id;
    const tile = button("", `frame tile${selected ? " selected" : ""}`, () => selectItem(item.id));
    tile.setAttribute("aria-pressed", String(selected));
    const top = node("span", undefined, "tile-top");
    top.append(kindIcon(item.kind), node("span", tileBadge(item), "tile-badge"));
    tile.append(top, node("div", item.title, "tile-title"));
    const meta = itemMeta(item);
    if (meta) tile.append(node("div", meta, "tile-meta"));
    if (item.tags.length) tile.append(tagList(item.tags, "tile-tags"));
    return tile;
  }
  function noteSourceLabel(note) {
    return note.source === "agent_report" ? "Agent report" : "Shared note";
  }
  function noteTile(note) {
    const tile = button("", "frame tile", () => editNote(note));
    const top = node("span", undefined, "tile-top");
    top.append(kindIcon("note"));
    tile.append(top, node("div", note.title, "tile-title"));
    if (note.body) tile.append(node("div", note.body, "tile-preview"));
    const labels = note.readonly ? [noteSourceLabel(note), ...note.tags] : note.tags;
    if (labels.length) tile.append(tagList(labels, "tile-tags"));
    return tile;
  }
  function boardSection(label, tiles) {
    const section = node("section");
    const head = node("div", label, "board-section-head");
    head.append(node("span", String(tiles.length)));
    const stack = node("div", undefined, "board-stack");
    stack.append(...tiles);
    section.append(head, stack);
    return section;
  }
  function renderBoard() {
    const overview = state.overview;
    const board = node("div", undefined, "board");
    board.append(node("h2", overview?.space.name || "Workspace", "board-title"));
    const prompts = node("div", undefined, "board-prompts");
    promptIdeas.forEach((text) => prompts.append(button(text, "chip", () => askAbout(text))));
    board.append(prompts);
    if (!overview) return board;
    const sections = [];
    kinds.forEach((kind) => {
      const items = overview.items.filter((item) => item.kind === kind).sort(byRecent);
      if (items.length) sections.push(boardSection(kindLabels[kind], items.map(boardTile)));
    });
    if (overview.notes.length) sections.push(boardSection("Notes", overview.notes.map(noteTile)));
    if (!sections.length) {
      const blank = node("div", undefined, "board-empty");
      blank.append(node("strong", "Nothing here yet"),
        node("p", "Add files, emails, and events so the assistant can work with them."));
      const add = button("Add to workspace", "btn primary", openAdd);
      blank.append(add);
      board.append(blank);
      return board;
    }
    const grid = node("div", undefined, "board-grid");
    grid.append(...sections);
    board.append(grid);
    return board;
  }
  function renderScope() {
    const counts = state.overview?.counts;
    if (!counts) { $("scope-count").textContent = ""; return; }
    const parts = [
      [counts.files, "file"], [counts.mail, "email"], [counts.events, "event"], [counts.notes, "note"],
    ].filter(([value]) => value).map(([value, label]) => `${value} ${label}${value === 1 ? "" : "s"}`);
    $("scope-count").textContent = parts.length ? `Reads only ${parts.join(", ")}` : "Add items to give it context";
  }

  function renderOverview() {
    if (!state.overview) return;
    const counts = state.overview.counts;
    renderSources([
      { kind: "file", label: "Files", value: counts.files },
      { kind: "mail", label: "Emails", value: counts.mail },
      { kind: "event", label: "Events", value: counts.events },
      { kind: "note", label: "Notes", value: counts.notes },
    ]);
    const now = Date.now();
    const events = state.overview.items
      .filter((item) => item.kind === "event" && item.meta.start && new Date(item.meta.start).getTime() >= now)
      .sort((a, b) => new Date(a.meta.start) - new Date(b.meta.start)).slice(0, 4);
    const upcoming = $("upcoming");
    upcoming.replaceChildren();
    if (!events.length) upcoming.append(node("p", "No upcoming events", "hint"));
    events.forEach((item) => {
      const row = button("", "event-row", () => selectItem(item.id));
      const date = new Date(item.meta.start);
      const tile = node("div", undefined, "date-tile");
      tile.append(node("span", date.toLocaleDateString("en-US", { month: "short" })),
        node("b", date.toLocaleDateString("en-US", { day: "numeric" })));
      const text = node("div", undefined, "event-text");
      text.append(node("div", item.title, "event-title"),
        node("div", formatDate(item.meta.start, { hour: "numeric", minute: "2-digit" }), "event-time"));
      row.append(tile, text);
      upcoming.append(row);
    });
    const tags = $("overview-tags");
    tags.replaceChildren();
    state.overview.tags.forEach((tag) => tags.append(node("span", tag, "tag")));
    if (!state.overview.tags.length) tags.append(node("p", "Tags you add appear here", "hint"));
  }
  function detailRows(item) {
    const long = { dateStyle: "medium", timeStyle: "short" };
    const rows = item.kind === "mail"
      ? [["From", item.meta.from], ["Date", formatDate(item.meta.date, long) || item.meta.date], ["Preview", item.meta.snippet]]
      : item.kind === "event"
        ? [["Starts", formatDate(item.meta.start, long)], ["Ends", formatDate(item.meta.end, long)],
          ["Location", item.meta.location], ["Details", item.meta.description]]
        : [["Size", fileSize(item.meta.size)], ["Location", item.ref]];
    return rows.filter(([, value]) => value);
  }
  function renderSelection() {
    const item = state.overview?.items.find((entry) => entry.id === state.selected);
    if (!item) state.selected = "";
    $("overview-view").hidden = Boolean(item);
    $("selection-view").hidden = !item;
    $("inspector-close").hidden = !item;
    $("inspector-title").textContent = item ? kindNames[item.kind] : "Overview";
    const view = $("selection-view");
    view.replaceChildren();
    if (!item) return;
    const head = node("section", undefined, "isec selection-head");
    head.append(kindIcon(item.kind), node("div", item.title, "selection-title"));
    const details = node("section", undefined, "isec");
    detailRows(item).forEach(([label, value]) => {
      const row = node("div", undefined, "prop");
      row.append(node("span", label, "prop-label"), node("span", value, "prop-value"));
      details.append(row);
    });
    const tags = node("section", undefined, "isec");
    tags.append(node("h2", "Tags"));
    if (item.tags.length) tags.append(tagList(item.tags, "tag-cloud"));
    else tags.append(node("p", "No tags yet", "hint"));
    const edit = button("Edit tags", "btn", () => openTags(item.id, item.tags));
    edit.prepend(icon("tag"));
    tags.append(edit);
    const actions = node("section", undefined, "isec actions");
    const ask = button("Ask about this", "btn primary", () => askAbout(`Summarize ${item.title}`));
    const remove = button("Remove from workspace", "btn danger", () => removeItem(item.id));
    actions.append(ask, remove);
    view.append(head, ...(details.childElementCount ? [details] : []), tags, actions);
  }
  function reflectSelection() {
    renderContent();
    if (!state.messages.length) renderThread();
    renderSelection();
  }
  function selectItem(id) {
    state.selected = state.selected === id ? "" : id;
    reflectSelection();
  }
  function renderSources(sources) {
    const mix = $("source-mix");
    mix.replaceChildren();
    if (!sources.some((source) => source.value)) {
      mix.append(node("p", "Nothing collected yet", "hint"));
      return;
    }
    const bar = node("div", undefined, "source-bar");
    bar.setAttribute("aria-hidden", "true");
    sources.forEach(({ kind, value }) => {
      if (!value) return;
      const segment = node("span", undefined, kind);
      segment.style.flexGrow = String(value);
      bar.append(segment);
    });
    mix.append(bar);
    sources.forEach(({ kind, label, value }) => {
      const row = node("div", undefined, "source-row");
      row.append(node("span", undefined, `key ${kind}`), node("span", label), node("b", String(value)));
      mix.append(row);
    });
  }

  function renderAll() {
    renderSide();
    renderContent();
    renderNotes();
    renderHeader();
    renderThread();
    renderOverview();
    renderSelection();
    setTab(state.tab);
  }
  async function refresh() {
    state.spaces = (await call("spaces")).spaces;
    if (!state.space || !state.spaces.some((space) => space.id === state.space)) {
      state.space = state.spaces[0]?.id || "";
    }
    renderSpaces();
    if (!state.space) return;
    state.overview = await call("overview", { space: state.space });
    if (state.chat && !state.overview.chats.some((chat) => chat.id === state.chat)) {
      state.chat = "";
      state.messages = [];
    }
    renderAll();
  }

  async function loadCandidates() {
    const kind = $("candidate-kind").value;
    $("file-location-wrap").hidden = kind !== "file";
    const results = $("candidate-results");
    results.replaceChildren(empty("Loading…"));
    const values = await call("candidates", {
      kind,
      query: $("candidate-query").value,
      location: $("file-location").value || ".",
    });
    results.replaceChildren();
    const items = values.items || [];
    if (!items.length) {
      results.append(empty(kind === "file" ? "No matching items in this folder." : "No matching items."));
      return;
    }
    items.forEach((item) => {
      const isDirectory = kind === "file" && item.is_dir;
      const row = button("", "candidate-row", async () => {
        if (isDirectory) {
          $("file-location").value = item.ref;
          await loadCandidates();
          return;
        }
        try {
          await call("add", { space: state.space, kind, ref: item.ref || item.id, tags: $("new-item-tags").value });
          $("add-dialog").close();
          $("new-item-tags").value = "";
          await refresh();
          notice("Added to workspace");
        } catch (error) { showError(error); }
      });
      const text = node("span", undefined, "candidate-text");
      const title = kind === "file" ? item.name : item.subject || item.title || "Untitled";
      const detail = kind === "file" ? item.ref : kind === "mail"
        ? [item.from || item.sender, item.date].filter(Boolean).join(" · ")
        : [item.start, item.location].filter(Boolean).join(" · ");
      text.append(node("b", isDirectory ? `${title}/` : title), node("small", detail));
      row.append(kindIcon(isDirectory ? "folder" : kind), text);
      results.append(row);
    });
  }
  async function openAdd() {
    $("candidate-query").value = "";
    $("new-item-tags").value = "";
    $("file-location").value = ".";
    $("add-dialog").showModal();
    try { await loadCandidates(); } catch (error) { showError(error); }
  }
  function setNoteReadonly(readonly) {
    ["note-title", "note-body", "note-tags"].forEach((id) => { $(id).readOnly = readonly; });
    $("save-note").hidden = readonly;
  }
  function editNote(note) {
    setNoteReadonly(Boolean(note?.readonly));
    $("note-dialog-title").textContent = note?.readonly ? noteSourceLabel(note) : note ? "Edit note" : "New note";
    $("note-id").value = note?.id || "";
    $("note-title").value = note?.title || "";
    $("note-body").value = note?.body || "";
    $("note-tags").value = note?.tags?.join(", ") || "";
    $("delete-note").hidden = !note || note.readonly;
    $("note-dialog").showModal();
  }
  function saveAnswerAsNote(body) {
    setNoteReadonly(false);
    $("note-dialog-title").textContent = "Save chat as a note";
    $("note-id").value = "";
    $("note-title").value = `Chat excerpt · ${new Date().toLocaleDateString("en-US")}`;
    $("note-body").value = body;
    $("note-tags").value = "";
    $("delete-note").hidden = true;
    $("note-dialog").showModal();
  }
  function openDocument(body) {
    const title = "Workspace note";
    $("document-title").value = title;
    $("document-path").value = `~/Documents/Workspace/${state.overview.space.name}/${title}.md`;
    $("document-chat").value = state.chat;
    $("document-message").value = body;
    $("document-dialog").showModal();
  }
  function openTags(id, tags) {
    $("tags-id").value = id;
    $("tags-value").value = tags.join(", ");
    $("tags-dialog").showModal();
  }
  async function removeItem(id) {
    try { await call("remove", { space: state.space, id }); await refresh(); notice("Removed from workspace"); }
    catch (error) { showError(error); }
  }
  function closeOn(buttonId, dialogId) {
    $(buttonId).addEventListener("click", () => $(dialogId).close());
  }

  document.querySelectorAll(".ptab").forEach((el) => el.addEventListener("click", () => setTab(el.dataset.tab)));
  $("space-button").addEventListener("click", (event) => {
    event.stopPropagation();
    setMenu($("space-menu").hidden);
  });
  document.addEventListener("click", (event) => {
    if (!$("space-menu").hidden && !event.target.closest(".space-switch")) setMenu(false);
  });
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    setMenu(false);
    if (state.selected && !document.querySelector("dialog[open]")) { state.selected = ""; reflectSelection(); }
  });
  $("inspector-close").addEventListener("click", () => { state.selected = ""; reflectSelection(); });
  $("thread").addEventListener("click", (event) => {
    if (state.selected && !event.target.closest("button")) { state.selected = ""; reflectSelection(); }
  });
  $("add-content").addEventListener("click", openAdd);
  $("candidate-kind").addEventListener("change", () => loadCandidates().catch(showError));
  $("browse-files").addEventListener("click", () => loadCandidates().catch(showError));
  $("candidate-query").addEventListener("input", () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => loadCandidates().catch(showError), 250);
  });
  $("file-location").addEventListener("change", () => loadCandidates().catch(showError));
  $("content-search").addEventListener("input", renderContent);
  $("content-sort").addEventListener("click", () => {
    state.sort = state.sort === "recent" ? "name" : "recent";
    renderContent();
  });
  $("prompt").addEventListener("input", autosize);
  $("prompt").addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      $("composer").requestSubmit();
    }
  });
  $("composer").addEventListener("submit", async (event) => {
    event.preventDefault();
    const prompt = $("prompt").value.trim();
    if (!prompt || $("send").disabled) return;
    $("prompt").value = "";
    autosize();
    $("send").disabled = true;
    state.messages.push({ role: "user", content: prompt }, { role: "assistant", pending: true });
    renderThread();
    try {
      const result = await call("ask", { space: state.space, prompt, chat: state.chat || undefined });
      state.chat = result.chat;
      await refresh();
      state.messages = (await call("messages", { chat: state.chat })).messages;
      renderThread();
    } catch (error) {
      state.messages = state.messages.filter((message) => !message.pending);
      state.messages.push({ role: "assistant", content: `Couldn't complete the response: ${error.message}` });
      renderThread();
      showError(error);
    } finally { $("send").disabled = false; $("prompt").focus(); }
  });
  $("note-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    try {
      await call("note_save", {
        space: state.space, id: $("note-id").value || undefined,
        title: $("note-title").value, body: $("note-body").value, tags: $("note-tags").value,
      });
      $("note-dialog").close();
      await refresh();
      notice("Note saved");
    } catch (error) { showError(error); }
  });
  $("delete-note").addEventListener("click", async () => {
    if (!window.confirm("Delete this note?")) return;
    try {
      await call("note_delete", { id: $("note-id").value });
      $("note-dialog").close();
      await refresh();
      notice("Note deleted");
    } catch (error) { showError(error); }
  });
  $("tags-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    try {
      await call("tag", { space: state.space, id: $("tags-id").value, tags: $("tags-value").value });
      $("tags-dialog").close();
      await refresh();
    } catch (error) { showError(error); }
  });
  $("space-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    try {
      const created = await call("space_save", { name: $("space-name").value });
      $("space-dialog").close();
      state.space = created.id;
      state.chat = "";
      state.messages = [];
      await refresh();
    } catch (error) { showError(error); }
  });
  $("document-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    try {
      await call("save_document", {
        space: state.space,
        title: $("document-title").value,
        body: $("document-message").value,
        path: $("document-path").value,
      });
      $("document-dialog").close();
      await refresh();
      notice("Document saved");
    } catch (error) { showError(error); }
  });
  closeOn("close-note", "note-dialog");
  closeOn("cancel-note", "note-dialog");
  closeOn("close-tags", "tags-dialog");
  closeOn("cancel-tags", "tags-dialog");
  closeOn("close-space", "space-dialog");
  closeOn("cancel-space", "space-dialog");
  closeOn("close-document", "document-dialog");
  closeOn("cancel-document", "document-dialog");

  YuOsApp.ready.then(async (app) => {
    state.app = app;
    try { await refresh(); }
    catch (error) { showError(error); }
  }).catch(showError);
}());
