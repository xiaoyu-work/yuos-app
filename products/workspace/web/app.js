(function () {
  "use strict";
  const $ = (id) => document.getElementById(id);
  const state = { app: null, spaces: [], space: "", overview: null, tab: "chat", chat: "", messages: [], tag: "" };
  const iconPaths = {
    file: "M6 3.75h8l4 4v12.5H6z M14 3.75v4h4 M9 12h6 M9 15h6",
    mail: "M4 6.25h16v11.5H4z M4.5 7l7.5 5.75L19.5 7",
    event: "M5 6.5h14v13H5z M8 4.5v4M16 4.5v4M5 10h14",
    folder: "M3.75 7h6l1.75 2h8.75v9.5H3.75z M3.75 9h16.5",
  };
  const kindLabels = { file: "Files", mail: "Emails", event: "Events" };
  let noticeTimer;

  function notice(text, error) {
    const node = $("notice");
    node.textContent = text;
    node.className = `notice show${error ? " error" : ""}`;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => { node.className = "notice"; }, 3200);
  }
  async function call(name, args) {
    return YuOsApp.call(`workspace.${name}`, args || {});
  }
  function node(tag, text, className) {
    const el = document.createElement(tag);
    if (text !== undefined) el.textContent = text;
    if (className) el.className = className;
    return el;
  }
  function itemIcon(kind, className) {
    const wrap = node("span", undefined, `kind-icon ${kind} ${className || ""}`.trim());
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", iconPaths[kind] || iconPaths.file);
    svg.append(path);
    wrap.append(svg);
    return wrap;
  }
  function button(text, className, action) {
    const el = node("button", text, className);
    el.type = "button";
    el.addEventListener("click", action);
    return el;
  }
  function showError(error) {
    notice(error && error.message ? error.message : String(error), true);
  }
  function selectedSpace() {
    return state.space;
  }
  function setTab(tab) {
    state.tab = tab;
    document.querySelectorAll(".tab").forEach((el) => el.classList.toggle("active", el.dataset.tab === tab));
    $("chat-list").hidden = tab !== "chat";
    $("side-content").hidden = tab !== "content";
    $("side-notes").hidden = tab !== "notes";
    renderHeader();
    $("new-note").hidden = tab !== "notes";
    renderSide();
  }
  function renderHeader() {
    const activeChat = state.overview?.chats.find((chat) => chat.id === state.chat);
    $("view-title").textContent = activeChat?.title || "New conversation";
    $("view-subtitle").textContent = state.overview?.space.name || "Workspace";
  }
  function empty(text) {
    return node("div", text, "empty-state");
  }
  function formatDate(value, options) {
    const date = new Date(value);
    return Number.isNaN(date.getTime()) ? "" : date.toLocaleString("en-US", options || { dateStyle: "medium" });
  }
  function countLabel(value, singular) {
    return `${value} ${singular}${value === 1 ? "" : "s"}`;
  }
  function renderSpaces() {
    const select = $("space-select");
    select.replaceChildren(...state.spaces.map((space) => {
      const option = node("option", space.name);
      option.value = space.id;
      return option;
    }));
    select.value = state.space;
  }
  function renderSide() {
    if (!state.overview) return;
    $("chat-count").textContent = String(state.overview.chats.length);
    $("library-count").textContent = String(state.overview.items.length);
    $("note-count").textContent = String(state.overview.notes.length);
    const chatList = $("chat-list");
    chatList.replaceChildren(node("div", "Recent chats", "side-label"));
    chatList.append(button("＋ New chat", "side-row", () => {
      state.chat = "";
      state.messages = [];
      renderHeader();
      renderSide();
      renderThread();
    }));
    state.overview.chats.forEach((chat) => {
      const row = button("", `side-row${state.chat === chat.id ? " active" : ""}`, async () => {
        state.chat = chat.id;
        try {
          state.messages = (await call("messages", { chat: chat.id })).messages;
          renderHeader();
          renderThread();
          renderSide();
        } catch (error) { showError(error); }
      });
      row.append(node("span", "", "side-dot"), node("span", chat.title));
      const entry = node("div", undefined, "chat-entry");
      const remove = button("×", "chat-delete", async () => {
        if (!window.confirm("Delete this conversation and its messages?")) return;
        try {
          await call("chat_delete", { id: chat.id });
          if (state.chat === chat.id) { state.chat = ""; state.messages = []; }
          await refresh();
        } catch (error) { showError(error); }
      });
      remove.title = "Delete chat";
      remove.setAttribute("aria-label", `Delete chat: ${chat.title}`);
      entry.append(row, remove);
      chatList.append(entry);
    });

  }
  function renderThread() {
    const thread = $("thread");
    thread.replaceChildren();
    if (!state.messages.length) {
      const welcome = node("div", undefined, "welcome");
      welcome.append(node("div", state.overview?.space.name || "Workspace", "welcome-eyebrow"));
      welcome.append(node("h1", "What are we working on?"));
      const prompts = node("div", undefined, "welcome-prompts");
      ["Summarize this workspace", "Find tasks and dates", "Draft an email"].forEach((text) => {
        prompts.append(button(text, "prompt-chip", () => {
          $("prompt").value = text;
          $("prompt").focus();
        }));
      });
      welcome.append(prompts);
      const recent = state.overview?.items.slice().sort((a, b) => b.added.localeCompare(a.added)).slice(0, 3) || [];
      if (recent.length) {
        const section = node("section", undefined, "recent-sources");
        const heading = node("div", undefined, "recent-sources-heading");
        heading.append(node("span", "Recently added"), node("span", String(recent.length)));
        const cards = node("div", undefined, "recent-source-grid");
        recent.forEach((item) => {
          const card = button("", "recent-source-card", () => {
            $("prompt").value = `Summarize ${item.title}`;
            $("prompt").focus();
          });
          card.append(itemIcon(item.kind, "recent-source-icon"));
          const details = node("span", undefined, "recent-source-details");
          details.append(node("span", kindLabels[item.kind] || "Item", "recent-source-kind"));
          details.append(node("strong", item.title, "recent-source-title"));
          if (item.tags.length) details.append(node("span", item.tags.slice(0, 2).join(" · "), "recent-source-tags"));
          card.append(details);
          cards.append(card);
        });
        section.append(heading, cards);
        welcome.append(section);
      }
      thread.append(welcome);
    } else {
      state.messages.forEach((message) => {
        const row = node("article", undefined, `message ${message.role}`);
        row.append(node("div", message.content, "message-body"));
        if (message.role === "assistant") {
          const actions = node("div", undefined, "message-actions");
          actions.append(button("Save as note", "text-button", () => saveAnswerAsNote(message.content)));
          actions.append(button("Save as document", "text-button", () => openDocument(message.content)));
          row.append(actions);
        }
        thread.append(row);
      });
      thread.scrollTop = thread.scrollHeight;
    }
    const counts = state.overview?.counts;
    $("scope-count").textContent = counts
      ? `Workspace sources · ${countLabel(counts.files, "file")} · ${countLabel(counts.mail, "email")} · ${countLabel(counts.events, "event")}`
      : "";
  }
  function renderContent() {
    if (!state.overview) return;
    const query = $("content-search").value.trim().toLocaleLowerCase();
    const sort = $("content-sort").value;
    const filters = $("tag-filters");
    filters.replaceChildren();
    filters.append(button("All items", `tag-chip${state.tag ? "" : " selected"}`, () => { state.tag = ""; renderContent(); }));
    state.overview.tags.forEach((tag) => {
      filters.append(button(tag, `tag-chip${state.tag === tag ? " selected" : ""}`, () => {
        state.tag = state.tag === tag ? "" : tag;
        renderContent();
      }));
    });
    const list = $("content-list");
    list.replaceChildren();
    const kindNames = ["file", "mail", "event"];
    kindNames.forEach((kind) => {
      let items = state.overview.items.filter((item) => item.kind === kind
        && (!query || `${item.title} ${item.ref}`.toLocaleLowerCase().includes(query))
        && (!state.tag || item.tags.includes(state.tag)));
      items = items.slice().sort((a, b) => sort === "name"
        ? a.title.localeCompare(b.title, "en")
        : b.added.localeCompare(a.added));
      if (!items.length) return;
      const group = node("section");
      const heading = node("div", undefined, "group-heading");
      heading.append(node("span", kindLabels[kind]),
        node("span", String(items.length)));
      group.append(heading);
      items.forEach((item) => {
        const row = node("article", undefined, "content-row");
        row.append(itemIcon(kind, "content-icon"));
        const info = node("div", undefined, "content-info");
        info.append(node("div", item.title, "content-title"));
        info.append(node("div", item.ref, "content-meta"));
        if (item.tags.length) {
          const tags = node("div", undefined, "row-tags");
          item.tags.forEach((tag) => tags.append(node("span", tag, "row-tag")));
          info.append(tags);
        }
        const actions = node("div", undefined, "row-actions");
        actions.append(button("Tags", "small-action", () => openTags(item.id, item.tags)));
        actions.append(button("Remove", "small-action", () => removeItem(item.id)));
        row.append(info, actions);
        group.append(row);
      });
      list.append(group);
    });
    if (!list.childElementCount) list.append(empty(state.overview.items.length ? "No items match these filters." : "Your library is empty."));
  }
  function renderNotes() {
    const list = $("side-notes");
    list.replaceChildren();
    list.append(node("div", "Workspace notes", "side-label"));
    state.overview.notes.forEach((note) => {
      const row = button("", "note-row", () => editNote(note));
      row.append(node("span", note.title, "note-title"), node("span", note.body, "note-preview"));
      if (note.tags.length) row.append(node("span", note.tags.join(" · "), "note-tags"));
      list.append(row);
    });
    if (state.overview.notes.length === 0) list.append(empty("No notes yet."));
  }
  function renderOverview() {
    if (!state.overview) return;
    const counts = state.overview.counts;
    $("metrics").replaceChildren(
      metric(counts.files, "Files"), metric(counts.mail, "Emails"),
      metric(counts.events, "Events"), metric(counts.notes, "Notes"),
    );
    renderSourceMix(counts);
    const now = Date.now();
    const events = state.overview.items
      .filter((item) => item.kind === "event" && item.meta.start && new Date(item.meta.start).getTime() >= now)
      .sort((a, b) => new Date(a.meta.start) - new Date(b.meta.start)).slice(0, 4);
    const upcoming = $("upcoming");
    upcoming.replaceChildren();
    if (!events.length) upcoming.append(node("p", "No upcoming events in this workspace.", "form-help"));
    events.forEach((item) => {
      const row = node("div", undefined, "event-row");
      const date = new Date(item.meta.start);
      const dateCard = node("div", undefined, "event-date");
      if (!Number.isNaN(date.getTime())) {
        dateCard.append(node("span", date.toLocaleDateString("en-US", { month: "short" })),
          node("b", date.toLocaleDateString("en-US", { day: "numeric" })));
      }
      const detail = node("div");
      detail.append(node("div", item.title, "event-title"), node("div", formatDate(item.meta.start, { hour: "2-digit", minute: "2-digit" }), "event-time"));
      row.append(dateCard, detail);
      upcoming.append(row);
    });
    const tags = $("overview-tags");
    tags.replaceChildren();
    state.overview.tags.forEach((tag) => tags.append(node("span", tag, "tag-chip")));
    if (!tags.childElementCount) tags.append(node("span", "Add tags as you collect items.", "form-help"));
  }
  function renderSourceMix(counts) {
    const sources = [
      { kind: "file", label: "Files", value: counts.files },
      { kind: "mail", label: "Emails", value: counts.mail },
      { kind: "event", label: "Events", value: counts.events },
    ];
    const total = sources.reduce((sum, source) => sum + source.value, 0);
    const mix = $("source-mix");
    mix.replaceChildren();
    if (!total) {
      mix.append(empty("Your saved files, emails, and events will appear here."));
      return;
    }
    const bar = node("div", undefined, "source-bar");
    bar.setAttribute("role", "img");
    bar.setAttribute("aria-label", sources.map(({ label, value }) => `${value} ${label.toLowerCase()}`).join(", "));
    sources.forEach(({ kind, label, value }) => {
      if (!value) return;
      const segment = node("span", undefined, `source-segment ${kind}`);
      segment.style.flexGrow = String(value);
      segment.title = `${value} ${label}`;
      bar.append(segment);
    });
    const legend = node("div", undefined, "source-legend");
    sources.forEach(({ kind, label, value }) => {
      const row = node("div", undefined, "source-legend-row");
      row.append(node("span", undefined, `source-key ${kind}`), node("span", label), node("strong", String(value)));
      legend.append(row);
    });
    mix.append(bar, legend);
  }
  function metric(value, label) {
    const box = node("div", undefined, "metric");
    box.append(node("strong", String(value)), node("span", label));
    return box;
  }
  async function refresh() {
    const [spacesResult] = await Promise.all([call("spaces")]);
    state.spaces = spacesResult.spaces;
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
    renderSide();
    renderHeader();
    renderThread();
    renderContent();
    renderNotes();
    renderOverview();
    setTab(state.tab);
  }
  async function loadCandidates() {
    const kind = $("candidate-kind").value;
    $("file-location-wrap").hidden = kind !== "file";
    const results = $("candidate-results");
    results.replaceChildren(node("div", "Loading…", "empty-state"));
    const values = await call("candidates", {
      kind,
      query: $("candidate-query").value,
      location: $("file-location").value || ".",
    });
    results.replaceChildren();
    const items = values.items || [];
    if (!items.length) {
      results.append(node("div", kind === "file" ? "No matching items in this folder." : "No matching items.", "empty-state"));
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
          await call("add", {
            space: selectedSpace(), kind, ref: item.ref || item.id,
            tags: $("new-item-tags").value,
          });
          $("add-dialog").close();
          $("new-item-tags").value = "";
          await refresh();
          notice("Added to workspace");
        } catch (error) { showError(error); }
      });
      const icon = itemIcon(isDirectory ? "folder" : kind, "candidate-kind");
      const text = node("span");
      const title = kind === "file" ? item.name : item.subject || item.title || "Untitled";
      const detail = kind === "file" ? item.ref : kind === "mail"
        ? `${item.from || item.sender || ""}${item.date ? ` · ${item.date}` : ""}`
        : `${item.start || ""}${item.location ? ` · ${item.location}` : ""}`;
      text.append(node("b", `${isDirectory ? "Open folder · " : ""}${title}`), node("small", detail));
      row.append(icon, text);
      results.append(row);
    });
  }
  function editNote(note) {
    $("note-dialog-title").textContent = note ? "Edit note" : "New note";
    $("note-id").value = note?.id || "";
    $("note-title").value = note?.title || "";
    $("note-body").value = note?.body || "";
    $("note-tags").value = note?.tags?.join(", ") || "";
    $("delete-note").hidden = !note;
    $("note-dialog").showModal();
  }
  function saveAnswerAsNote(body) {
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
    try { await call("remove", { id }); await refresh(); notice("Removed from workspace"); }
    catch (error) { showError(error); }
  }
  document.querySelectorAll(".tab").forEach((el) => el.addEventListener("click", () => setTab(el.dataset.tab)));
  $("space-select").addEventListener("change", async (event) => {
    state.space = event.target.value;
    state.chat = "";
    state.messages = [];
    try { await refresh(); } catch (error) { showError(error); }
  });
  $("add-content").addEventListener("click", async () => {
    $("candidate-query").value = "";
    $("new-item-tags").value = "";
    $("file-location").value = ".";
    $("add-dialog").showModal();
    try { await loadCandidates(); } catch (error) { showError(error); }
  });
  $("candidate-kind").addEventListener("change", () => loadCandidates().catch(showError));
  $("browse-files").addEventListener("click", () => loadCandidates().catch(showError));
  $("candidate-query").addEventListener("input", () => {
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => loadCandidates().catch(showError), 250);
  });
  $("file-location").addEventListener("change", () => loadCandidates().catch(showError));
  $("composer").addEventListener("submit", async (event) => {
    event.preventDefault();
    const prompt = $("prompt").value.trim();
    if (!prompt) return;
    $("prompt").value = "";
    $("send").disabled = true;
    state.messages.push({ role: "user", content: prompt });
    renderThread();
    try {
      const result = await call("ask", { space: state.space, prompt, chat: state.chat || undefined });
      state.chat = result.chat;
      await refresh();
      state.messages = (await call("messages", { chat: state.chat })).messages;
      renderThread();
    } catch (error) {
      state.messages.push({ role: "assistant", content: `Couldn't complete the response: ${error.message}` });
      renderThread();
      showError(error);
    } finally { $("send").disabled = false; $("prompt").focus(); }
  });
  $("content-search").addEventListener("input", renderContent);
  $("content-sort").addEventListener("change", renderContent);
  $("new-note").addEventListener("click", () => editNote(null));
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
  $("close-note").addEventListener("click", () => $("note-dialog").close());
  $("cancel-note").addEventListener("click", () => $("note-dialog").close());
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
      await call("tag", { id: $("tags-id").value, tags: $("tags-value").value });
      $("tags-dialog").close();
      await refresh();
    } catch (error) { showError(error); }
  });
  $("close-tags").addEventListener("click", () => $("tags-dialog").close());
  $("cancel-tags").addEventListener("click", () => $("tags-dialog").close());
  $("new-space").addEventListener("click", () => { $("space-name").value = ""; $("space-dialog").showModal(); });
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
  $("close-space").addEventListener("click", () => $("space-dialog").close());
  $("cancel-space").addEventListener("click", () => $("space-dialog").close());
  $("delete-space").addEventListener("click", async () => {
    if (state.spaces.length < 2 || !window.confirm("Delete this workspace and its contents? This can't be undone.")) return;
    try {
      await call("space_delete", { id: state.space });
      state.space = "";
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
  $("close-document").addEventListener("click", () => $("document-dialog").close());
  $("cancel-document").addEventListener("click", () => $("document-dialog").close());

  YuOsApp.ready.then(async (app) => {
    state.app = app;
    try { await refresh(); }
    catch (error) { showError(error); }
  }).catch(showError);
}());
