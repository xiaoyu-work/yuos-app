(function () {
  "use strict";

  const $ = (id) => document.getElementById(id);
  const SVG_NS = "http://www.w3.org/2000/svg";

  const TAG_COLORS = ["blue", "green", "amber", "purple", "red", "teal", "pink", "slate"];
  const SEC_COLORS = ["blue", "emerald", "amber", "violet", "rose", "slate"];
  const DECK_THEMES = ["cobalt", "obsidian", "emerald", "sunset", "minimal"];

  const ICONS = {
    folder: "M3.5 6.5h6l2 2.2H20.5V19H3.5z",
    doc: "M6 3.5h8L18.5 8v12.5H6zM14 3.5V8h4.5M9 12h6M9 15.5h4.5",
    deck: "M3.5 5h17v11h-17zM8.5 20h7M12 16v4M7.5 9h4.5M7.5 12h8",
    sheet: "M4 5h16v14H4zM4 9.5h16M4 14h16M9.5 5v14",
    pdf: "M6 3.5h8L18.5 8v12.5H6zM14 3.5V8h4.5M8.5 14.5h7M8.5 11.5h4",
    image: "M4 5h16v14H4zM8.5 9.5a1.5 1.5 0 1 0 0 .01zM4.5 17l4.5-4.5 3.5 3.5 3-3 4 4",
    code: "M9 8l-4 4 4 4M15 8l4 4-4 4M13 6l-2 12",
    archive: "M5 4.5h14v15H5zM12 4.5v9M10.5 8h3M10.5 11h3",
    file: "M6 3.5h8L18.5 8v12.5H6zM14 3.5V8h4.5",
    mail: "M3.8 6.5h16.4v11H3.8zM4.2 7.2l7.8 5.8 7.8-5.8",
    event: "M4.5 6h15v13.5h-15zM4.5 10h15M8.5 3.8v4M15.5 3.8v4",
    widget: "M5 7.5l2 2 3.5-3.5M13 8h6M5 15.5l2 2 3.5-3.5M13 16h6",
    checklist: "M5 7.5l2 2 3.5-3.5M13 8h6M5 15.5l2 2 3.5-3.5M13 16h6",
    milestones: "M6 4v16M6 6h11l-2.5 3L17 12H6",
    metrics: "M5 18V12M10 18V7M15 18v-4M20 18V5",
    note: "M5 4.5h14v11l-4 4H5zM15 15.5v4",
    agent_report: "M12 3l2.1 5.4L19.5 10.5l-5.4 2.1L12 18l-2.1-5.4L4.5 10.5l5.4-2.1z",
    owner_note: "M5 4.5h14v11l-4 4H5zM15 15.5v4",
    open: "M14 4h6v6M20 4l-8.5 8.5M10 6H5v13h13v-5",
    lock: "M7 11V8a5 5 0 0 1 10 0v3M5.5 11h13v9h-13z",
    unlock: "M7 11V8a5 5 0 0 1 9.5-2M5.5 11h13v9h-13z",
    check: "M5 12.5l4.5 4.5L19 7.5",
    plus: "M12 5v14M5 12h14",
    trash: "M5 7h14M9 7V4.5h6V7M7 7l1 12.5h8L17 7",
    tag: "M4 4h7l9 9-7 7-9-9zM8.5 8.5h.01",
    spark: "M12 3l2.1 5.4L19.5 10.5l-5.4 2.1L12 18l-2.1-5.4L4.5 10.5l5.4-2.1z",
    section: "M4 7h16v13H4zM4 4h7v3H4z",
    close: "M6 6l12 12M18 6L6 18",
    more: "M6 12h.01M12 12h.01M18 12h.01",
    play: "M8 5.5l11 6.5-11 6.5z",
    save: "M5 4.5h11.5L19.5 7.5v12h-14.5zM8.5 4.5v5h7v-5M8.5 19.5v-6h7v6",
    chevron: "M9 6l6 6-6 6",
  };

  const TYPE_LABELS = {
    folder: "Folder", doc: "Document", deck: "Slides", sheet: "Spreadsheet",
    pdf: "PDF", image: "Image", code: "Code", archive: "Archive", file: "File",
    mail: "Mail", event: "Event", widget: "Widget", checklist: "Checklist",
    milestones: "Milestones", metrics: "Metrics", note: "Note",
    agent_report: "Agent Report", owner_note: "Owner Note",
  };

  const APP_LABELS = {
    wordcraft: "WordCraft", deckcraft: "DeckCraft", gridcraft: "GridCraft",
    files: "Files", mail: "Yu Mail", calendar: "Calendar", editor: "Edit",
  };

  const state = {
    app: null,
    spaces: [],
    space: "",
    overview: null,
    view: "canvas",
    tool: "select",
    spaceHeld: false,
    panX: 36,
    panY: 28,
    zoom: 1,
    selected: new Set(),
    query: "",
    filterKind: "",
    filterExt: "",
    filterTags: new Set(),
    filterDays: 0,
    sortBy: "modified",
    sortDir: -1,
    openTabs: [],      // [{id, data, dirty, docMode, slideIdx}]
    activeTab: "",
    chat: "",
    messages: [],
    aiMode: "auto",
    importKind: "file",
    tagDraft: [],
    tagDraftColor: "blue",
    presSlides: [],
    presTheme: "cobalt",
    presIdx: 0,
    expandedFolders: new Set(),
    expandedCardFolders: new Set(),
    folderEntries: new Map(),
  };

  let noticeTimer = null;

  function el(tag, text, className) {
    const node = document.createElement(tag);
    if (text !== undefined && text !== null) node.textContent = String(text);
    if (className) node.className = className;
    return node;
  }

  function svgIcon(name, sizeClass) {
    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("class", `ic${sizeClass ? ` ${sizeClass}` : ""}`);
    const p = document.createElementNS(SVG_NS, "path");
    p.setAttribute("d", ICONS[name] || ICONS.file);
    svg.append(p);
    return svg;
  }

  function typeGlyph(subtype, small) {
    const key = ICONS[subtype] ? subtype : "file";
    const wrap = el("span", null, `type-glyph ${key}${small ? " sm" : ""}`);
    wrap.append(svgIcon(key, small ? "xs" : "sm"));
    return wrap;
  }

  function notice(text, isError) {
    const box = $("notice");
    box.textContent = text;
    box.className = `notice show${isError ? " error" : ""}`;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => { box.className = "notice"; }, 2800);
  }

  function showError(err) {
    notice(err && err.message ? err.message : String(err), true);
  }

  async function call(name, args) {
    return YuOsApp.call(`workspace.${name}`, args || {});
  }

  function snap(v) {
    return Math.round(v / 8) * 8;
  }

  function formatSize(bytes) {
    if (!Number.isFinite(bytes) || bytes < 0) return "";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1048576) return `${Math.round(bytes / 1024)} KB`;
    return `${(bytes / 1048576).toFixed(1)} MB`;
  }

  function formatRelDate(iso) {
    if (!iso) return "";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return "";
    const diff = Date.now() - d.getTime();
    const mins = Math.round(diff / 60000);
    if (mins >= 0 && mins < 60) return mins <= 1 ? "Just now" : `${mins}m ago`;
    const hrs = Math.round(diff / 3600000);
    if (hrs >= 0 && hrs < 24) return `${hrs}h ago`;
    const days = Math.round(diff / 86400000);
    if (days > 0 && days <= 6) return `${days}d ago`;
    return d.toLocaleDateString("en-US", { month: "short", day: "numeric" });
  }

  function allEntries() {
    if (!state.overview) return [];
    return [...state.overview.items, ...state.overview.notes];
  }

  function findEntry(id) {
    const found = allEntries().find((e) => e.id === id);
    if (found) return found;
    if (typeof id === "string" && id.startsWith("path:")) {
      const p = id.slice(5);
      const name = p.replace(/\/+$/, "").split("/").pop() || p;
      return { id, kind: "file", subtype: "file", ref: p, title: name, isSubfile: true };
    }
    return null;
  }

  async function ensureFolderLoaded(path, force) {
    if (!force && state.folderEntries.has(path)) return state.folderEntries.get(path);
    const res = await call("open_item", { space: state.space, id: `path:${path}` });
    const entries = res.entries || [];
    state.folderEntries.set(path, entries);
    return entries;
  }

  function layoutOf(id) {
    return state.overview?.layout?.[id] || { x: 96, y: 112, w: 276, h: 180, section_id: "", ai_enabled: true };
  }

  function tagColor(name) {
    return state.overview?.tag_colors?.[name] || "slate";
  }

  function renderTagPills(tags, maxCount) {
    const wrap = el("div", null, "c-tags");
    const shown = maxCount ? tags.slice(0, maxCount) : tags;
    shown.forEach((t) => {
      const pill = el("span", null, "tag-pill");
      pill.append(el("span", null, `tag-dot ${tagColor(t)}`), el("span", t));
      wrap.append(pill);
    });
    if (maxCount && tags.length > maxCount) {
      wrap.append(el("span", `+${tags.length - maxCount}`, "c-meta"));
    }
    return wrap;
  }

  /* Filtering & Sorting */
  function hasActiveFilters() {
    return Boolean(
      state.query || state.filterKind || state.filterExt || state.filterTags.size || state.filterDays
    );
  }

  function matchesFilter(entry) {
    if (state.query) {
      const hay = [
        entry.title, entry.ref || "", entry.body || "",
        entry.meta?.from || "", entry.meta?.snippet || "", entry.meta?.preview || "",
        ...(entry.tags || []),
      ].join(" ").toLowerCase();
      if (!hay.includes(state.query)) return false;
    }
    if (state.filterKind) {
      if (state.filterKind === "deliverables") {
        if (!entry.deliverable) return false;
      } else if (entry.subtype !== state.filterKind && entry.kind !== state.filterKind) {
        return false;
      }
    }
    if (state.filterExt) {
      if ((entry.ext || "").toLowerCase() !== state.filterExt) return false;
    }
    if (state.filterTags.size) {
      const set = new Set(entry.tags || []);
      for (const t of state.filterTags) {
        if (!set.has(t)) return false;
      }
    }
    if (state.filterDays > 0) {
      const ts = new Date(entry.modified || entry.added || 0).getTime();
      if (!ts || Date.now() - ts > state.filterDays * 86400000) return false;
    }
    return true;
  }

  function compareEntries(a, b) {
    let res = 0;
    if (state.sortBy === "name") {
      res = a.title.localeCompare(b.title, "en", { sensitivity: "base" });
    } else if (state.sortBy === "size") {
      res = (a.meta?.size || 0) - (b.meta?.size || 0);
    } else if (state.sortBy === "type") {
      res = (a.subtype || a.kind).localeCompare(b.subtype || b.kind);
    } else if (state.sortBy === "added") {
      res = String(a.added || "").localeCompare(String(b.added || ""));
    } else {
      res = String(a.modified || "").localeCompare(String(b.modified || ""));
    }
    return res * state.sortDir;
  }

  /* Popovers */
  function closeAllMenus() {
    [
      "space-menu", "filter-type-menu", "filter-tag-menu",
      "filter-time-menu", "sort-menu", "chat-select-menu",
    ].forEach((id) => {
      const node = $(id);
      if (node) node.hidden = true;
    });
    $("ctx-menu").hidden = true;
  }

  function toggleMenu(menuId) {
    const target = $(menuId);
    if (!target) return;
    const wasOpen = !target.hidden;
    closeAllMenus();
    if (!wasOpen) {
      target.classList.remove("align-right");
      target.hidden = false;
      if (!target.classList.contains("chat-pop-menu")) {
        const rect = target.getBoundingClientRect();
        if (rect.right > window.innerWidth - 8) {
          target.classList.add("align-right");
        }
      }
    }
  }

  /* Topbar & Filter Menus */
  function renderSpaceMenu() {
    const current = state.spaces.find((s) => s.id === state.space);
    $("space-label").textContent = current ? current.name : "Workspace";
    const menu = $("space-menu");
    menu.replaceChildren();
    state.spaces.forEach((sp) => {
      const btn = el("button", null, `pop-item${sp.id === state.space ? " selected" : ""}`);
      btn.type = "button";
      btn.append(el("span", sp.name, "pop-label"));
      if (sp.id === state.space) btn.append(svgIcon("check", "xs"));
      btn.onclick = async () => {
        closeAllMenus();
        if (sp.id === state.space) return;
        state.space = sp.id;
        state.selected.clear();
        state.openTabs = [];
        state.activeTab = "";
        state.chat = "";
        state.messages = [];
        await refresh();
        fitCanvas();
      };
      menu.append(btn);
    });
    menu.append(el("div", null, "pop-sep"));
    const createBtn = el("button", null, "pop-item");
    createBtn.type = "button";
    createBtn.append(svgIcon("plus", "xs"), el("span", "New project…", "pop-label"));
    createBtn.onclick = () => {
      closeAllMenus();
      openSpaceDialog(null);
    };
    const renameBtn = el("button", null, "pop-item");
    renameBtn.type = "button";
    renameBtn.append(svgIcon("doc", "xs"), el("span", "Rename project…", "pop-label"));
    renameBtn.onclick = () => {
      closeAllMenus();
      openSpaceDialog(current);
    };
    const archBtn = el("button", null, "pop-item danger");
    archBtn.type = "button";
    archBtn.disabled = state.spaces.length < 2;
    archBtn.append(svgIcon("trash", "xs"), el("span", "Archive project", "pop-label"));
    archBtn.onclick = async () => {
      closeAllMenus();
      if (!window.confirm("Archive this project? Shared files remain intact in Yu OS.")) return;
      try {
        await call("space_archive", { id: state.space });
        state.space = "";
        state.openTabs = [];
        state.activeTab = "";
        await refresh();
      } catch (e) { showError(e); }
    };
    menu.append(createBtn, renameBtn, archBtn);
  }

  function renderFilterControls() {
    const entries = allEntries();
    // Type & Extension menu
    const typeLabel = state.filterExt
      ? `.${state.filterExt}`
      : state.filterKind
        ? (state.filterKind === "deliverables" ? "Deliverables" : TYPE_LABELS[state.filterKind] || state.filterKind)
        : "Type";
    $("filter-type-label").textContent = typeLabel;
    $("filter-type-btn").classList.toggle("has-value", Boolean(state.filterKind || state.filterExt));

    const typeMenu = $("filter-type-menu");
    typeMenu.replaceChildren();
    const kinds = [
      ["", "All types"],
      ["deliverables", "Deliverables"],
      ["folder", "Folders"],
      ["doc", "Documents"],
      ["deck", "Slide decks"],
      ["sheet", "Spreadsheets"],
      ["pdf", "PDFs"],
      ["image", "Images"],
      ["code", "Code"],
      ["mail", "Mail"],
      ["event", "Calendar events"],
      ["widget", "Widgets"],
      ["note", "Notes"],
    ];
    kinds.forEach(([val, label]) => {
      const b = el("button", null, `pop-item${state.filterKind === val && !state.filterExt ? " selected" : ""}`);
      b.type = "button";
      if (val && val !== "deliverables") b.append(typeGlyph(val, true));
      b.append(el("span", label, "pop-label"));
      b.onclick = () => {
        state.filterKind = val;
        state.filterExt = "";
        closeAllMenus();
        renderMain();
        renderFilterControls();
      };
      typeMenu.append(b);
    });
    const exts = Array.from(new Set(entries.map((e) => e.ext).filter(Boolean))).sort();
    if (exts.length) {
      typeMenu.append(el("div", null, "pop-sep"), el("div", "Extensions", "pop-sec-label"));
      const wrap = el("div", null, "ext-chips");
      exts.forEach((ext) => {
        const chip = el("button", `.${ext}`, `ext-chip${state.filterExt === ext ? " selected" : ""}`);
        chip.type = "button";
        chip.onclick = () => {
          state.filterExt = state.filterExt === ext ? "" : ext;
          state.filterKind = "";
          closeAllMenus();
          renderMain();
          renderFilterControls();
        };
        wrap.append(chip);
      });
      typeMenu.append(wrap);
    }

    // Tag menu
    const tagCount = state.filterTags.size;
    $("filter-tag-label").textContent = tagCount ? `Tags (${tagCount})` : "Tags";
    $("filter-tag-btn").classList.toggle("has-value", tagCount > 0);
    const tagMenu = $("filter-tag-menu");
    tagMenu.replaceChildren();
    const tags = state.overview?.tags || [];
    if (!tags.length) {
      tagMenu.append(el("div", "No tags yet", "nav-empty"));
    } else {
      tags.forEach((t) => {
        const active = state.filterTags.has(t);
        const b = el("button", null, `pop-item${active ? " selected" : ""}`);
        b.type = "button";
        b.append(el("span", null, `tag-dot ${tagColor(t)}`), el("span", t, "pop-label"));
        if (active) b.append(svgIcon("check", "xs"));
        b.onclick = () => {
          if (active) state.filterTags.delete(t);
          else state.filterTags.add(t);
          renderMain();
          renderNavigator();
          renderFilterControls();
        };
        tagMenu.append(b);
      });
    }

    // Time menu
    const timeOptions = [
      [0, "Any time"],
      [1, "Today"],
      [7, "Last 7 days"],
      [30, "Last 30 days"],
    ];
    const activeTime = timeOptions.find(([days]) => days === state.filterDays) || timeOptions[0];
    $("filter-time-label").textContent = activeTime[1];
    $("filter-time-btn").classList.toggle("has-value", state.filterDays > 0);
    const timeMenu = $("filter-time-menu");
    timeMenu.replaceChildren();
    timeOptions.forEach(([days, label]) => {
      const b = el("button", null, `pop-item${state.filterDays === days ? " selected" : ""}`);
      b.type = "button";
      b.append(el("span", label, "pop-label"));
      if (state.filterDays === days) b.append(svgIcon("check", "xs"));
      b.onclick = () => {
        state.filterDays = days;
        closeAllMenus();
        renderFilterControls();
        renderMain();
      };
      timeMenu.append(b);
    });

    // Sort menu
    const sortNames = {
      modified: "Modified", added: "Added", name: "Name", size: "Size", type: "Type",
    };
    $("sort-label").textContent = `${sortNames[state.sortBy]} ${state.sortDir === 1 ? "↑" : "↓"}`;
    const sortMenu = $("sort-menu");
    sortMenu.replaceChildren();
    Object.entries(sortNames).forEach(([key, label]) => {
      const b = el("button", null, `pop-item${state.sortBy === key ? " selected" : ""}`);
      b.type = "button";
      b.append(el("span", label, "pop-label"));
      if (state.sortBy === key) b.append(el("span", state.sortDir === 1 ? "↑" : "↓"));
      b.onclick = () => {
        if (state.sortBy === key) state.sortDir *= -1;
        else {
          state.sortBy = key;
          state.sortDir = key === "name" || key === "type" ? 1 : -1;
        }
        closeAllMenus();
        renderMain();
        renderFilterControls();
      };
      sortMenu.append(b);
    });

    $("clear-filters").hidden = !hasActiveFilters();
  }

  /* Left Navigator */
  function renderNavigator() {
    if (!state.overview) return;
    const entries = allEntries();

    // Deliverables
    const delivBox = $("nav-deliverables");
    delivBox.replaceChildren();
    const deliverables = state.overview.items.filter((i) => i.deliverable);
    if (!deliverables.length) {
      delivBox.append(el("div", "No docs or decks yet", "nav-empty"));
    } else {
      deliverables.forEach((item) => delivBox.append(makeNavRow(item)));
    }

    // Colored tags
    const tagBox = $("nav-tags");
    tagBox.replaceChildren();
    const tags = state.overview.tags || [];
    if (!tags.length) {
      tagBox.append(el("div", "Right-click any card to tag", "nav-empty"));
    } else {
      tags.forEach((t) => {
        const count = entries.filter((e) => (e.tags || []).includes(t)).length;
        const active = state.filterTags.has(t);
        const row = el("button", null, `nav-row${active ? " selected" : ""}`);
        row.type = "button";
        row.append(
          el("span", null, `tag-dot ${tagColor(t)}`),
          el("span", t, "nav-row-title"),
          el("span", count, "nav-count")
        );
        row.onclick = () => {
          if (active) state.filterTags.delete(t);
          else state.filterTags.add(t);
          renderNavigator();
          renderFilterControls();
          renderMain();
        };
        row.oncontextmenu = (ev) => {
          ev.preventDefault();
          openTagColorMenu(ev.clientX, ev.clientY, t);
        };
        tagBox.append(row);
      });
    }

    // Sources
    const sources = [...state.overview.items.filter((i) => !i.deliverable), ...state.overview.notes];
    $("nav-source-count").textContent = String(sources.length);
    const srcBox = $("nav-sources");
    srcBox.replaceChildren();
    if (!sources.length) {
      srcBox.append(el("div", "Empty project", "nav-empty"));
    } else {
      sources.forEach((item) => srcBox.append(makeNavRow(item)));
    }
  }

  function makeNavRow(entry) {
    const isFolder = entry.subtype === "folder" || Boolean(entry.meta?.directory);
    if (!isFolder) {
      const row = el("button", null, `nav-row${state.selected.has(entry.id) ? " selected" : ""}`);
      row.type = "button";
      row.dataset.entryId = entry.id;
      row.draggable = true;
      row.append(typeGlyph(entry.subtype || entry.kind, true), el("span", entry.title, "nav-row-title"));
      row.onclick = (ev) => {
        selectSingleOrToggle(entry.id, ev.metaKey || ev.ctrlKey || ev.shiftKey);
        focusCardOnCanvas(entry.id);
      };
      row.ondblclick = () => openInStage(entry.id);
      row.ondragstart = (ev) => {
        ev.dataTransfer.setData("application/x-yuos-card", entry.id);
        ev.dataTransfer.effectAllowed = "move";
      };
      row.oncontextmenu = (ev) => {
        ev.preventDefault();
        if (!state.selected.has(entry.id)) {
          state.selected = new Set([entry.id]);
          reflectSelectionUI();
        }
        openCardContextMenu(ev.clientX, ev.clientY, entry);
      };
      return row;
    }

    const folderPath = entry.ref;
    const isOpen = state.expandedFolders.has(folderPath);
    const wrap = el("div", null, "nav-node");

    const row = el("button", null, `nav-row has-twisty${state.selected.has(entry.id) ? " selected" : ""}`);
    row.type = "button";
    row.dataset.entryId = entry.id;
    row.draggable = true;

    const twisty = el("span", null, `nav-twisty${isOpen ? " open" : ""}`);
    twisty.append(svgIcon("chevron", "xs"));

    const toggleFolder = async (ev) => {
      if (ev) ev.stopPropagation();
      if (state.expandedFolders.has(folderPath)) {
        state.expandedFolders.delete(folderPath);
        renderNavigator();
      } else {
        state.expandedFolders.add(folderPath);
        renderNavigator();
        try {
          await ensureFolderLoaded(folderPath);
          renderNavigator();
        } catch (err) { showError(err); }
      }
    };
    twisty.onclick = toggleFolder;

    row.append(twisty, typeGlyph("folder", true), el("span", entry.title, "nav-row-title"));
    row.onclick = async (ev) => {
      selectSingleOrToggle(entry.id, ev.metaKey || ev.ctrlKey || ev.shiftKey);
      focusCardOnCanvas(entry.id);
      if (!ev.metaKey && !ev.ctrlKey && !ev.shiftKey) {
        await toggleFolder();
      }
    };
    row.ondblclick = (ev) => {
      ev.stopPropagation();
      openInStage(entry.id);
    };
    row.ondragstart = (ev) => {
      ev.dataTransfer.setData("application/x-yuos-card", entry.id);
      ev.dataTransfer.effectAllowed = "move";
    };
    row.oncontextmenu = (ev) => {
      ev.preventDefault();
      if (!state.selected.has(entry.id)) {
        state.selected = new Set([entry.id]);
        reflectSelectionUI();
      }
      openCardContextMenu(ev.clientX, ev.clientY, entry);
    };
    wrap.append(row);

    if (isOpen) {
      wrap.append(renderFolderSubtree(folderPath, 1, "nav"));
    }
    return wrap;
  }

  function renderFolderSubtree(folderPath, depth, surface) {
    const box = el("div", null, "nav-tree-children");
    if (!state.folderEntries.has(folderPath)) {
      box.append(el("div", "Loading…", "nav-tree-empty"));
      return box;
    }
    const items = state.folderEntries.get(folderPath) || [];
    if (!items.length) {
      box.append(el("div", "Empty folder", "nav-tree-empty"));
      return box;
    }
    const openSet = surface === "card" ? state.expandedCardFolders : state.expandedFolders;
    const rerender = surface === "card"
      ? () => renderMain()
      : surface === "stage"
        ? () => renderSplitStage()
        : () => renderNavigator();

    items.forEach((child) => {
      const subId = `path:${child.path}`;
      if (child.directory) {
        const subOpen = openSet.has(child.path);
        const node = el("div", null, "nav-node");
        const row = el(
          "button",
          null,
          `${surface === "card" ? "c-folder-row" : "nav-row has-twisty"}${state.selected.has(subId) ? " selected" : ""}`
        );
        row.type = "button";
        row.dataset.entryId = subId;
        row.draggable = true;

        const twisty = el("span", null, `nav-twisty${subOpen ? " open" : ""}`);
        twisty.append(svgIcon("chevron", "xs"));

        const toggleSub = async (ev) => {
          if (ev) ev.stopPropagation();
          if (openSet.has(child.path)) {
            openSet.delete(child.path);
            rerender();
          } else {
            openSet.add(child.path);
            rerender();
            try {
              await ensureFolderLoaded(child.path);
              rerender();
            } catch (err) { showError(err); }
          }
        };
        twisty.onclick = toggleSub;

        row.append(twisty, typeGlyph("folder", true), el("span", child.name, "nav-row-title"));
        row.onpointerdown = (ev) => ev.stopPropagation();
        row.onclick = async (ev) => {
          ev.stopPropagation();
          selectSingleOrToggle(subId, ev.metaKey || ev.ctrlKey || ev.shiftKey);
          await toggleSub();
        };
        row.ondblclick = (ev) => {
          ev.stopPropagation();
          openInStage(subId);
        };
        row.ondragstart = (ev) => {
          ev.stopPropagation();
          ev.dataTransfer.setData("text/plain", child.path);
          ev.dataTransfer.effectAllowed = "copy";
        };
        row.oncontextmenu = (ev) => {
          ev.preventDefault();
          ev.stopPropagation();
          state.selected = new Set([subId]);
          reflectSelectionUI();
          openSubfileContextMenu(ev.clientX, ev.clientY, child);
        };
        node.append(row);
        if (subOpen && depth < 12) {
          node.append(renderFolderSubtree(child.path, depth + 1, surface));
        }
        box.append(node);
      } else {
        const row = el(
          "button",
          null,
          `${surface === "card" ? "c-folder-row" : "nav-row has-twisty"}${state.selected.has(subId) ? " selected" : ""}`
        );
        row.type = "button";
        row.dataset.entryId = subId;
        row.draggable = true;
        row.append(
          el("span", null, "nav-twisty-spacer"),
          typeGlyph(child.subtype || "file", true),
          el("span", child.name, "nav-row-title")
        );
        row.onpointerdown = (ev) => ev.stopPropagation();
        row.onclick = (ev) => {
          ev.stopPropagation();
          selectSingleOrToggle(subId, ev.metaKey || ev.ctrlKey || ev.shiftKey);
          if (!ev.metaKey && !ev.ctrlKey && !ev.shiftKey) {
            openInStage(subId);
          }
        };
        row.ondblclick = (ev) => {
          ev.stopPropagation();
          openInStage(subId);
        };
        row.ondragstart = (ev) => {
          ev.stopPropagation();
          ev.dataTransfer.setData("text/plain", child.path);
          ev.dataTransfer.effectAllowed = "copy";
        };
        row.oncontextmenu = (ev) => {
          ev.preventDefault();
          ev.stopPropagation();
          state.selected = new Set([subId]);
          reflectSelectionUI();
          openSubfileContextMenu(ev.clientX, ev.clientY, child);
        };
        box.append(row);
      }
    });
    return box;
  }

  function openSubfileContextMenu(clientX, clientY, child) {
    closeAllMenus();
    const menu = $("ctx-menu");
    menu.replaceChildren();
    const subId = `path:${child.path}`;
    const pseudo = {
      id: subId,
      kind: "file",
      subtype: child.subtype || (child.directory ? "folder" : "file"),
      ref: child.path,
      title: child.name,
    };
    menu.append(ctxItem("Open in workspace", "open", () => openInStage(subId)));
    const extTarget = externalTargetFor(pseudo);
    if (extTarget) {
      menu.append(ctxItem(`Open in ${APP_LABELS[extTarget]}`, "open", () => launchExternal(extTarget, child.path)));
    }
    menu.append(
      ctxItem("Pin to canvas", "plus", async () => {
        try {
          await call("add", { space: state.space, kind: "file", ref: child.path });
          await refresh();
          notice(`Pinned ${child.name}`);
        } catch (err) { showError(err); }
      }),
      el("div", null, "pop-sep"),
      ctxItem("Ask AI about this", "spark", () => {
        state.selected = new Set([subId]);
        reflectSelectionUI();
        ensureAiDrawerOpen();
        $("prompt").focus();
      })
    );
    positionMenu(menu, clientX, clientY);
  }

  /* Canvas Transforms */
  function applyCanvasTransform() {
    $("canvas-plane").style.transform = `translate(${state.panX}px, ${state.panY}px) scale(${state.zoom})`;
    const vp = $("canvas-viewport");
    const step = Math.max(10, 20 * state.zoom);
    vp.style.backgroundSize = `${step}px ${step}px`;
    vp.style.backgroundPosition = `${state.panX}px ${state.panY}px`;
    $("zoom-reset").textContent = `${Math.round(state.zoom * 100)}%`;
  }

  function screenToCanvas(clientX, clientY) {
    const rect = $("canvas-viewport").getBoundingClientRect();
    return {
      x: (clientX - rect.left - state.panX) / state.zoom,
      y: (clientY - rect.top - state.panY) / state.zoom,
    };
  }

  function setZoom(nextZoom, anchorX, anchorY) {
    const clamped = Math.min(1.85, Math.max(0.32, nextZoom));
    const rect = $("canvas-viewport").getBoundingClientRect();
    const ax = anchorX !== undefined ? anchorX - rect.left : rect.width / 2;
    const ay = anchorY !== undefined ? anchorY - rect.top : rect.height / 2;
    const worldX = (ax - state.panX) / state.zoom;
    const worldY = (ay - state.panY) / state.zoom;
    state.zoom = clamped;
    state.panX = ax - worldX * clamped;
    state.panY = ay - worldY * clamped;
    applyCanvasTransform();
  }

  function fitCanvas() {
    const entries = allEntries();
    const sections = state.overview?.sections || [];
    if (!entries.length && !sections.length) {
      state.zoom = 1; state.panX = 64; state.panY = 48;
      applyCanvasTransform();
      return;
    }
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    entries.forEach((e) => {
      const l = layoutOf(e.id);
      minX = Math.min(minX, l.x); minY = Math.min(minY, l.y);
      maxX = Math.max(maxX, l.x + l.w); maxY = Math.max(maxY, l.y + l.h);
    });
    sections.forEach((s) => {
      minX = Math.min(minX, s.x); minY = Math.min(minY, s.y - 28);
      maxX = Math.max(maxX, s.x + s.w); maxY = Math.max(maxY, s.y + s.h);
    });
    const vp = $("canvas-viewport").getBoundingClientRect();
    const leftSafe = 68;
    const rightPad = 28;
    const vPad = 44;
    const availW = Math.max(180, vp.width - leftSafe - rightPad);
    const availH = Math.max(160, vp.height - vPad * 2);
    const bw = Math.max(200, maxX - minX);
    const bh = Math.max(160, maxY - minY);
    const scale = Math.min(1.1, Math.max(0.36, Math.min(availW / bw, availH / bh)));
    state.zoom = scale;
    state.panX = Math.round(leftSafe + (availW - bw * scale) / 2 - minX * scale);
    state.panY = Math.round(vPad + (availH - bh * scale) / 2 - minY * scale);
    applyCanvasTransform();
  }

  function focusCardOnCanvas(id) {
    if (state.view !== "canvas") return;
    const l = layoutOf(id);
    const vp = $("canvas-viewport").getBoundingClientRect();
    state.panX = Math.round(vp.width / 2 - (l.x + l.w / 2) * state.zoom);
    state.panY = Math.round(vp.height / 2 - (l.y + l.h / 2) * state.zoom);
    applyCanvasTransform();
  }

  /* Card Badge & Rich Body Rendering */
  function cardBadgeText(entry) {
    const sub = entry.subtype || entry.kind;
    if (sub === "deck") {
      const count = entry.meta?.slides?.length;
      return count ? `${count} slides` : (entry.ext || "PPTX");
    }
    if (sub === "sheet") {
      const r = entry.meta?.rows?.length || entry.meta?.table_preview?.length;
      return r ? `${r} rows` : (entry.ext || "SHEET");
    }
    if (sub === "folder") {
      return "Folder";
    }
    if (sub === "checklist") {
      const list = entry.meta?.entries || [];
      const done = list.filter((i) => i.done).length;
      return `${done}/${list.length}`;
    }
    if (entry.kind === "event") {
      return formatRelDate(entry.meta?.start) || "Event";
    }
    if (entry.kind === "mail") {
      return formatRelDate(entry.meta?.date) || "Mail";
    }
    if (entry.readonly && entry.source === "agent_report") return "Agent";
    if (entry.ext) return entry.ext.toUpperCase();
    return TYPE_LABELS[sub] || "Item";
  }

  function cardFooterMeta(entry) {
    if (entry.kind === "file") {
      const parts = [];
      if (entry.meta?.size !== undefined && !entry.meta?.directory) parts.push(formatSize(entry.meta.size));
      const rel = formatRelDate(entry.modified);
      if (rel) parts.push(rel);
      return parts.join(" · ");
    }
    if (entry.kind === "event") {
      const d = entry.meta?.start ? new Date(entry.meta.start) : null;
      const t = d && !Number.isNaN(d.getTime())
        ? d.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" })
        : "";
      return [t, entry.meta?.location].filter(Boolean).join(" · ");
    }
    return formatRelDate(entry.modified || entry.added);
  }

  function buildCardBody(entry) {
    const body = el("div", null, "c-body");
    const sub = entry.subtype || entry.kind;
    const meta = entry.meta || {};

    if (sub === "deck" && Array.isArray(meta.slides) && meta.slides.length) {
      const first = meta.slides[0];
      const mini = el("div", null, `c-slide-mini ${meta.theme || "cobalt"}`);
      mini.append(el("b", first.title || entry.title));
      if (first.subtitle) mini.append(el("span", first.subtitle));
      body.append(mini);
      return body;
    }

    if (sub === "sheet" && (Array.isArray(meta.columns) || Array.isArray(meta.table_preview))) {
      const cols = meta.columns || meta.table_preview?.[0] || [];
      const rows = meta.rows || (meta.table_preview ? meta.table_preview.slice(1) : []);
      const tbl = el("table", null, "c-mini-table");
      if (cols.length) {
        const tr = el("tr");
        cols.slice(0, 4).forEach((c) => tr.append(el("th", String(c))));
        tbl.append(tr);
      }
      rows.slice(0, 3).forEach((r) => {
        const tr = el("tr");
        r.slice(0, 4).forEach((c) => tr.append(el("td", String(c))));
        tbl.append(tr);
      });
      body.append(tbl);
      return body;
    }

    if (sub === "image" && meta.thumbnail) {
      const img = el("img", null, "c-thumb");
      img.src = meta.thumbnail;
      img.alt = entry.title;
      body.append(img);
      return body;
    }

    if (sub === "code") {
      const snippet = (meta.preview || entry.body || entry.ref || "").slice(0, 200);
      body.append(el("div", snippet, "c-code-box"));
      return body;
    }

    if (entry.kind === "widget" || sub === "checklist") {
      const entries = meta.entries || [];
      const done = entries.filter((i) => i.done).length;
      const pct = entries.length ? Math.round((done / entries.length) * 100) : 0;
      const wrap = el("div", null, "c-checklist");
      const bar = el("div", null, "c-progress");
      const fill = el("i");
      fill.style.width = `${pct}%`;
      bar.append(fill);
      wrap.append(bar);
      entries.slice(0, 4).forEach((todo, idx) => {
        const row = el("label", null, `c-todo-row${todo.done ? " done" : ""}`);
        const cb = el("input");
        cb.type = "checkbox";
        cb.checked = Boolean(todo.done);
        cb.onpointerdown = (ev) => ev.stopPropagation();
        cb.onchange = async (ev) => {
          ev.stopPropagation();
          const next = entries.map((item, i) => i === idx ? { ...item, done: cb.checked } : item);
          try {
            await call("artifact_save", {
              space: state.space, kind: "widget", id: entry.id, title: entry.title,
              content: JSON.stringify({ widget_type: "checklist", entries: next }),
            });
            await refresh();
          } catch (err) { showError(err); }
        };
        row.append(cb, el("span", todo.text));
        wrap.append(row);
      });
      body.append(wrap);
      return body;
    }

    if (entry.kind === "mail") {
      const sender = String(meta.from || "Unknown");
      const initial = sender.trim().charAt(0).toUpperCase() || "M";
      const fromLine = el("div", null, "c-mail-from");
      fromLine.append(el("span", initial, "avatar-sm"), el("span", sender.split("<")[0].trim() || sender));
      body.append(fromLine);
      if (meta.snippet) body.append(el("div", meta.snippet, "c-excerpt"));
      return body;
    }

    if (sub === "folder" && entry.ref) {
      const open = state.expandedCardFolders.has(entry.ref);
      const countLabel = meta.entry_count !== undefined ? `${meta.entry_count} items` : "Browse files";
      const toggleBtn = el("button", null, "c-folder-toggle");
      toggleBtn.type = "button";
      const chev = el("span", null, `nav-twisty${open ? " open" : ""}`);
      chev.append(svgIcon("chevron", "xs"));
      toggleBtn.append(chev, el("span", open ? "Hide contents" : countLabel));
      toggleBtn.onpointerdown = (ev) => ev.stopPropagation();
      toggleBtn.onclick = async (ev) => {
        ev.stopPropagation();
        const curLayout = layoutOf(entry.id);
        if (state.expandedCardFolders.has(entry.ref)) {
          state.expandedCardFolders.delete(entry.ref);
          renderMain();
        } else {
          state.expandedCardFolders.add(entry.ref);
          if (curLayout.h < 256) {
            state.overview.layout[entry.id] = { ...curLayout, h: 264 };
            call("layout_save", {
              space: state.space,
              updates: JSON.stringify([{ id: entry.id, h: 264 }]),
            }).catch(() => {});
          }
          renderMain();
          try {
            await ensureFolderLoaded(entry.ref);
            renderMain();
          } catch (err) { showError(err); }
        }
      };
      body.append(toggleBtn);
      if (open) {
        const treeWrap = el("div", null, "c-folder-tree");
        treeWrap.onwheel = (ev) => ev.stopPropagation();
        treeWrap.append(renderFolderSubtree(entry.ref, 1, "card"));
        body.append(treeWrap);
      } else if (meta.preview) {
        body.append(el("div", meta.preview, "c-excerpt"));
      }
      return body;
    }

    const folderHint = entry.ref && entry.ref.includes("/")
      ? `in ${entry.ref.split("/").slice(-2, -1)[0] || "/"}`
      : "";
    const preview = (entry.body || meta.preview || meta.description || folderHint)
      .replace(/^#+\s*/gm, "")
      .replace(/\*\*(.+?)\*\*/g, "$1")
      .replace(/`([^`]+)`/g, "$1")
      .trim();
    if (preview) body.append(el("div", preview, "c-excerpt"));
    return body;
  }

  /* Render Canvas */
  function renderCanvas() {
    const secLayer = $("canvas-sections");
    const cardLayer = $("canvas-cards");
    secLayer.replaceChildren();
    cardLayer.replaceChildren();
    if (!state.overview) return;

    // Sections
    (state.overview.sections || []).forEach((sec) => {
      const frame = el("div", null, `sec-frame ${sec.color || "blue"}`);
      frame.dataset.secId = sec.id;
      frame.style.left = `${sec.x}px`;
      frame.style.top = `${sec.y}px`;
      frame.style.width = `${sec.w}px`;
      frame.style.height = `${sec.h}px`;

      const header = el("div", sec.title, "sec-header");
      header.onpointerdown = (ev) => startSectionDrag(ev, sec, frame);
      header.ondblclick = (ev) => {
        ev.stopPropagation();
        promptRenameSection(sec);
      };
      frame.oncontextmenu = (ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        openSectionContextMenu(ev.clientX, ev.clientY, sec);
      };

      const resizer = el("div", null, "sec-resize");
      resizer.onpointerdown = (ev) => startSectionResize(ev, sec, frame);
      frame.append(header, resizer);
      secLayer.append(frame);
    });

    // Cards
    const filtering = hasActiveFilters();
    allEntries().forEach((entry) => {
      const l = layoutOf(entry.id);
      const selected = state.selected.has(entry.id);
      const matched = !filtering || matchesFilter(entry);
      const cls = [
        "c-card",
        entry.kind === "note" ? "note-card" : "",
        selected ? "selected" : "",
        !matched ? "dimmed" : "",
      ].filter(Boolean).join(" ");

      const card = el("article", null, cls);
      card.dataset.cardId = entry.id;
      card.style.left = `${l.x}px`;
      card.style.top = `${l.y}px`;
      card.style.width = `${l.w}px`;
      card.style.height = `${l.h}px`;

      const top = el("div", null, "c-top");
      top.append(typeGlyph(entry.subtype || entry.kind, false), el("span", cardBadgeText(entry), "c-badge"), el("span", null, "c-spacer"));
      if (l.ai_enabled === false) {
        const lock = el("span", null, "c-lock");
        lock.title = "Excluded from AI context";
        lock.append(svgIcon("lock", "xs"));
        top.append(lock);
      }
      const metaText = cardFooterMeta(entry);
      if (metaText) {
        top.append(el("span", metaText, "c-meta"));
      }
      const openBtn = el("button", null, "c-open-btn");
      openBtn.type = "button";
      openBtn.title = "Open in workspace";
      openBtn.append(svgIcon("open", "xs"));
      openBtn.onpointerdown = (ev) => ev.stopPropagation();
      openBtn.onclick = (ev) => { ev.stopPropagation(); openInStage(entry.id); };
      top.append(openBtn);

      const title = el("div", entry.title, "c-title");
      const body = buildCardBody(entry);
      card.append(top, title, body);
      if ((entry.tags || []).length > 0) {
        const foot = el("div", null, "c-foot");
        foot.append(renderTagPills(entry.tags, 3));
        card.append(foot);
      }

      ["nw", "ne", "sw", "se"].forEach((dir) => {
        const handle = el("div", null, `c-resize-handle ${dir}`);
        handle.onpointerdown = (ev) => startCardResize(ev, entry, card, dir);
        handle.ondblclick = (ev) => ev.stopPropagation();
        card.append(handle);
      });

      card.onpointerdown = (ev) => startCardPointer(ev, entry, card);
      card.ondblclick = (ev) => {
        ev.stopPropagation();
        openInStage(entry.id);
      };
      card.oncontextmenu = (ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        if (!state.selected.has(entry.id)) {
          state.selected = new Set([entry.id]);
          reflectSelectionUI();
        }
        openCardContextMenu(ev.clientX, ev.clientY, entry);
      };

      cardLayer.append(card);
    });

    applyCanvasTransform();
  }

  /* Render List Table View */
  function renderListView() {
    const tbody = $("list-tbody");
    const emptyBox = $("list-empty");
    tbody.replaceChildren();
    if (!state.overview) return;

    const rows = allEntries().filter(matchesFilter).sort(compareEntries);
    emptyBox.hidden = rows.length > 0;
    if (!rows.length) {
      emptyBox.textContent = hasActiveFilters() ? "No matching items." : "Project is empty.";
      return;
    }

    rows.forEach((entry) => {
      const l = layoutOf(entry.id);
      const selected = state.selected.has(entry.id);
      const tr = el("tr", null, selected ? "selected" : "");
      tr.dataset.cardId = entry.id;

      const tdCheck = el("td", null, "col-check");
      const cb = el("input");
      cb.type = "checkbox";
      cb.checked = selected;
      cb.onchange = () => selectSingleOrToggle(entry.id, true);
      tdCheck.append(cb);

      const tdName = el("td");
      const nameWrap = el("div", null, "row-name-cell");
      const textWrap = el("div", null, "row-name-text");
      textWrap.append(el("b", entry.title));
      let subline = "";
      if (entry.kind === "file") subline = entry.ref || "";
      else if (entry.kind === "mail") subline = [entry.meta?.from, entry.meta?.snippet].filter(Boolean).join(" — ");
      else if (entry.kind === "event") subline = [entry.meta?.location, entry.meta?.description].filter(Boolean).join(" · ");
      else if (entry.kind === "deck") subline = `${entry.meta?.slides?.length || 0} slides`;
      else if (entry.kind === "sheet") subline = (entry.meta?.columns || []).join(" · ");
      else if (entry.kind === "widget") {
        const list = entry.meta?.entries || [];
        subline = `${list.filter((i) => i.done).length} of ${list.length} completed`;
      } else {
        subline = (entry.body || "").replace(/^#+\s*/gm, "").replace(/\*\*(.+?)\*\*/g, "$1").trim().slice(0, 90);
      }
      if (subline) textWrap.append(el("span", subline));
      nameWrap.append(typeGlyph(entry.subtype || entry.kind, false), textWrap);
      tdName.append(nameWrap);

      const tdType = el("td");
      tdType.append(el("span", cardBadgeText(entry), "c-badge"));

      const tdTags = el("td");
      tdTags.append(renderTagPills(entry.tags || [], 4));

      const tdMod = el("td", formatRelDate(entry.modified || entry.added));
      const sizeStr = entry.meta?.size !== undefined && !entry.meta?.directory
        ? formatSize(entry.meta.size)
        : (entry.kind === "mail" ? "Yu Mail" : entry.kind === "event" ? "Calendar" : entry.deliverable ? "Studio" : "");
      const tdSize = el("td", sizeStr);

      const tdAi = el("td", null, "col-ai");
      const aiBtn = el("button", null, "icon-btn xs");
      aiBtn.type = "button";
      aiBtn.title = l.ai_enabled === false ? "Excluded from AI (click to allow)" : "Readable by AI (click to lock)";
      aiBtn.append(svgIcon(l.ai_enabled === false ? "lock" : "unlock", "xs"));
      aiBtn.onclick = (ev) => { ev.stopPropagation(); toggleAiAccess([entry.id], l.ai_enabled === false); };
      tdAi.append(aiBtn);

      const tdAct = el("td", null, "col-act");
      const openBtn = el("button", null, "icon-btn xs");
      openBtn.type = "button";
      openBtn.title = "Open";
      openBtn.append(svgIcon("open", "xs"));
      openBtn.onclick = (ev) => { ev.stopPropagation(); openInStage(entry.id); };
      const moreBtn = el("button", null, "icon-btn xs");
      moreBtn.type = "button";
      moreBtn.append(svgIcon("more", "xs"));
      moreBtn.onclick = (ev) => {
        ev.stopPropagation();
        openCardContextMenu(ev.clientX, ev.clientY, entry);
      };
      tdAct.append(openBtn, moreBtn);

      tr.onclick = (ev) => {
        if (ev.target.tagName === "INPUT") return;
        selectSingleOrToggle(entry.id, ev.metaKey || ev.ctrlKey || ev.shiftKey);
      };
      tr.ondblclick = () => openInStage(entry.id);
      tr.oncontextmenu = (ev) => {
        ev.preventDefault();
        if (!state.selected.has(entry.id)) {
          state.selected = new Set([entry.id]);
          reflectSelectionUI();
        }
        openCardContextMenu(ev.clientX, ev.clientY, entry);
      };

      tr.append(tdCheck, tdName, tdType, tdTags, tdMod, tdSize, tdAi, tdAct);
      tbody.append(tr);
    });
  }

  function renderMain() {
    const isCanvas = state.view === "canvas";
    $("canvas-viewport").hidden = !isCanvas;
    $("tool-rail").hidden = !isCanvas;
    $("zoom-hud").hidden = !isCanvas;
    $("tidy-btn").hidden = !isCanvas;
    $("list-viewport").hidden = isCanvas;
    if (isCanvas) renderCanvas();
    else renderListView();
    reflectSelectionUI();
  }

  /* Selection UI */
  function selectSingleOrToggle(id, additive) {
    if (additive) {
      if (state.selected.has(id)) state.selected.delete(id);
      else state.selected.add(id);
    } else {
      state.selected = new Set([id]);
    }
    reflectSelectionUI();
  }

  function reflectSelectionUI() {
    document.querySelectorAll(".c-card").forEach((elNode) => {
      elNode.classList.toggle("selected", state.selected.has(elNode.dataset.cardId));
    });
    document.querySelectorAll("[data-entry-id]").forEach((elNode) => {
      elNode.classList.toggle("selected", state.selected.has(elNode.dataset.entryId));
    });
    document.querySelectorAll("#list-tbody tr").forEach((tr) => {
      const on = state.selected.has(tr.dataset.cardId);
      tr.classList.toggle("selected", on);
      const cb = tr.querySelector("input[type='checkbox']");
      if (cb) cb.checked = on;
    });
    const count = state.selected.size;
    $("selection-bar").hidden = count < 2;
    $("selection-count").textContent = `${count} selected`;

    const badge = $("ai-context-badge");
    badge.hidden = count === 0;
    badge.textContent = String(count);

    renderAiContextStrip();
  }

  /* Pointer Interactions: Card Drag, Section Drag/Resize, Pan & Marquee */
  function startCardPointer(ev, entry, cardEl) {
    if (ev.button !== 0) return;
    closeAllMenus();
    if (state.tool === "pan" || state.spaceHeld) return;
    ev.stopPropagation();

    const additive = ev.shiftKey || ev.metaKey || ev.ctrlKey;
    if (!state.selected.has(entry.id)) {
      selectSingleOrToggle(entry.id, additive);
    } else if (additive) {
      selectSingleOrToggle(entry.id, true);
      return;
    }

    const startX = ev.clientX;
    const startY = ev.clientY;
    const ids = Array.from(state.selected);
    const origins = new Map();
    const domNodes = new Map();
    ids.forEach((id) => {
      const l = layoutOf(id);
      origins.set(id, { x: l.x, y: l.y, w: l.w, h: l.h });
      const node = document.querySelector(`.c-card[data-card-id="${CSS.escape(id)}"]`);
      if (node) domNodes.set(id, node);
    });

    let moved = false;
    cardEl.setPointerCapture(ev.pointerId);

    const onMove = (mev) => {
      const dxScreen = mev.clientX - startX;
      const dyScreen = mev.clientY - startY;
      if (!moved && Math.hypot(dxScreen, dyScreen) < 4) return;
      moved = true;
      const dx = dxScreen / state.zoom;
      const dy = dyScreen / state.zoom;
      origins.forEach((orig, id) => {
        const node = domNodes.get(id);
        if (node) {
          node.classList.add("dragging");
          node.style.left = `${Math.round(orig.x + dx)}px`;
          node.style.top = `${Math.round(orig.y + dy)}px`;
        }
      });
      highlightHoveredSection(origins.get(entry.id).x + dx, origins.get(entry.id).y + dy);
    };

    const onUp = async (uev) => {
      cardEl.removeEventListener("pointermove", onMove);
      cardEl.removeEventListener("pointerup", onUp);
      document.querySelectorAll(".sec-frame.drop-hover").forEach((n) => n.classList.remove("drop-hover"));
      domNodes.forEach((n) => n.classList.remove("dragging"));
      if (!moved) {
        if (state.selected.size > 1 && !additive) {
          state.selected = new Set([entry.id]);
          reflectSelectionUI();
        }
        return;
      }
      const dx = (uev.clientX - startX) / state.zoom;
      const dy = (uev.clientY - startY) / state.zoom;
      const updates = [];
      origins.forEach((orig, id) => {
        const nx = snap(orig.x + dx);
        const ny = snap(orig.y + dy);
        const secId = findContainingSection(nx + orig.w / 2, ny + orig.h / 2);
        state.overview.layout[id] = { ...layoutOf(id), x: nx, y: ny, section_id: secId };
        const node = domNodes.get(id);
        if (node) { node.style.left = `${nx}px`; node.style.top = `${ny}px`; }
        updates.push({ id, x: nx, y: ny, section_id: secId });
      });
      try { await call("layout_save", { space: state.space, updates: JSON.stringify(updates) }); }
      catch (err) { showError(err); }
    };

    cardEl.addEventListener("pointermove", onMove);
    cardEl.addEventListener("pointerup", onUp);
  }

  function startCardResize(ev, entry, cardEl, dir) {
    if (ev.button !== 0) return;
    ev.stopPropagation();
    ev.preventDefault();
    closeAllMenus();

    const MIN_W = 180, MAX_W = 900, MIN_H = 104, MAX_H = 720;
    const startX = ev.clientX;
    const startY = ev.clientY;
    const orig = { ...layoutOf(entry.id) };
    const rightEdge = orig.x + orig.w;
    const bottomEdge = orig.y + orig.h;
    const handleEl = ev.currentTarget;
    handleEl.setPointerCapture(ev.pointerId);
    cardEl.classList.add("resizing");

    let cur = { x: orig.x, y: orig.y, w: orig.w, h: orig.h };

    const computeRect = (clientX, clientY, shouldSnap) => {
      const dx = (clientX - startX) / state.zoom;
      const dy = (clientY - startY) / state.zoom;
      let w, x, h, y;
      if (dir.includes("e")) {
        const rawW = shouldSnap ? snap(orig.w + dx) : Math.round(orig.w + dx);
        w = Math.min(MAX_W, Math.max(MIN_W, rawW));
        x = orig.x;
      } else {
        const rawW = shouldSnap ? snap(orig.w - dx) : Math.round(orig.w - dx);
        w = Math.min(MAX_W, Math.max(MIN_W, rawW));
        x = rightEdge - w;
      }
      if (dir.includes("s")) {
        const rawH = shouldSnap ? snap(orig.h + dy) : Math.round(orig.h + dy);
        h = Math.min(MAX_H, Math.max(MIN_H, rawH));
        y = orig.y;
      } else {
        const rawH = shouldSnap ? snap(orig.h - dy) : Math.round(orig.h - dy);
        h = Math.min(MAX_H, Math.max(MIN_H, rawH));
        y = bottomEdge - h;
      }
      return { x, y, w, h };
    };

    const onMove = (mev) => {
      cur = computeRect(mev.clientX, mev.clientY, false);
      cardEl.style.left = `${cur.x}px`;
      cardEl.style.top = `${cur.y}px`;
      cardEl.style.width = `${cur.w}px`;
      cardEl.style.height = `${cur.h}px`;
    };

    const onUp = async (uev) => {
      handleEl.removeEventListener("pointermove", onMove);
      handleEl.removeEventListener("pointerup", onUp);
      cardEl.classList.remove("resizing");
      const finalRect = computeRect(uev.clientX, uev.clientY, true);
      const secId = findContainingSection(finalRect.x + finalRect.w / 2, finalRect.y + finalRect.h / 2);
      state.overview.layout[entry.id] = { ...orig, ...finalRect, section_id: secId };
      cardEl.style.left = `${finalRect.x}px`;
      cardEl.style.top = `${finalRect.y}px`;
      cardEl.style.width = `${finalRect.w}px`;
      cardEl.style.height = `${finalRect.h}px`;
      try {
        await call("layout_save", {
          space: state.space,
          updates: JSON.stringify([{ id: entry.id, ...finalRect, section_id: secId }]),
        });
      } catch (err) { showError(err); }
    };

    handleEl.addEventListener("pointermove", onMove);
    handleEl.addEventListener("pointerup", onUp);
  }

  function findContainingSection(cx, cy) {
    for (const sec of state.overview?.sections || []) {
      if (cx >= sec.x && cx <= sec.x + sec.w && cy >= sec.y && cy <= sec.y + sec.h) {
        return sec.id;
      }
    }
    return "";
  }

  function highlightHoveredSection(x, y) {
    const targetId = findContainingSection(x + 120, y + 80);
    document.querySelectorAll(".sec-frame").forEach((elNode) => {
      elNode.classList.toggle("drop-hover", elNode.dataset.secId === targetId);
    });
  }

  function startSectionDrag(ev, sec, frameEl) {
    if (ev.button !== 0) return;
    ev.stopPropagation();
    closeAllMenus();
    const startX = ev.clientX;
    const startY = ev.clientY;
    const origSec = { x: sec.x, y: sec.y };

    const memberIds = allEntries()
      .filter((e) => {
        const l = layoutOf(e.id);
        return l.section_id === sec.id || findContainingSection(l.x + l.w / 2, l.y + l.h / 2) === sec.id;
      })
      .map((e) => e.id);
    const memberOrigins = new Map(memberIds.map((id) => [id, { ...layoutOf(id) }]));

    let moved = false;
    ev.currentTarget.setPointerCapture(ev.pointerId);
    const target = ev.currentTarget;

    const onMove = (mev) => {
      const dxScreen = mev.clientX - startX;
      const dyScreen = mev.clientY - startY;
      if (!moved && Math.hypot(dxScreen, dyScreen) < 4) return;
      moved = true;
      const dx = dxScreen / state.zoom;
      const dy = dyScreen / state.zoom;
      frameEl.style.left = `${Math.round(origSec.x + dx)}px`;
      frameEl.style.top = `${Math.round(origSec.y + dy)}px`;
      memberOrigins.forEach((orig, id) => {
        const node = document.querySelector(`.c-card[data-card-id="${CSS.escape(id)}"]`);
        if (node) {
          node.style.left = `${Math.round(orig.x + dx)}px`;
          node.style.top = `${Math.round(orig.y + dy)}px`;
        }
      });
    };

    const onUp = async (uev) => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
      if (!moved) return;
      const dx = (uev.clientX - startX) / state.zoom;
      const dy = (uev.clientY - startY) / state.zoom;
      sec.x = snap(origSec.x + dx);
      sec.y = snap(origSec.y + dy);
      frameEl.style.left = `${sec.x}px`;
      frameEl.style.top = `${sec.y}px`;
      const updates = [];
      memberOrigins.forEach((orig, id) => {
        const nx = snap(orig.x + dx);
        const ny = snap(orig.y + dy);
        state.overview.layout[id] = { ...layoutOf(id), x: nx, y: ny, section_id: sec.id };
        updates.push({ id, x: nx, y: ny, section_id: sec.id });
      });
      try {
        await call("section_save", {
          space: state.space, id: sec.id, title: sec.title, color: sec.color,
          x: sec.x, y: sec.y, w: sec.w, h: sec.h,
        });
        if (updates.length) {
          await call("layout_save", { space: state.space, updates: JSON.stringify(updates) });
        }
      } catch (err) { showError(err); }
    };

    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
  }

  function startSectionResize(ev, sec, frameEl) {
    if (ev.button !== 0) return;
    ev.stopPropagation();
    const startX = ev.clientX;
    const startY = ev.clientY;
    const origW = sec.w;
    const origH = sec.h;
    const target = ev.currentTarget;
    target.setPointerCapture(ev.pointerId);

    const onMove = (mev) => {
      sec.w = Math.max(260, snap(origW + (mev.clientX - startX) / state.zoom));
      sec.h = Math.max(180, snap(origH + (mev.clientY - startY) / state.zoom));
      frameEl.style.width = `${sec.w}px`;
      frameEl.style.height = `${sec.h}px`;
    };

    const onUp = async () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
      try {
        await call("section_save", {
          space: state.space, id: sec.id, title: sec.title, color: sec.color,
          x: sec.x, y: sec.y, w: sec.w, h: sec.h,
        });
      } catch (err) { showError(err); }
    };

    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
  }

  function bindCanvasViewportEvents() {
    const vp = $("canvas-viewport");

    vp.addEventListener("wheel", (ev) => {
      ev.preventDefault();
      if (ev.ctrlKey || ev.metaKey) {
        const factor = Math.exp(-ev.deltaY * 0.0022);
        setZoom(state.zoom * factor, ev.clientX, ev.clientY);
      } else {
        state.panX -= ev.deltaX;
        state.panY -= ev.deltaY;
        applyCanvasTransform();
      }
    }, { passive: false });

    vp.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0 && ev.button !== 1) return;
      closeAllMenus();
      const panning = ev.button === 1 || state.tool === "pan" || state.spaceHeld;
      if (panning) {
        const sx = ev.clientX, sy = ev.clientY;
        const ox = state.panX, oy = state.panY;
        vp.setPointerCapture(ev.pointerId);
        const onMove = (mev) => {
          state.panX = ox + (mev.clientX - sx);
          state.panY = oy + (mev.clientY - sy);
          applyCanvasTransform();
        };
        const onUp = () => {
          vp.removeEventListener("pointermove", onMove);
          vp.removeEventListener("pointerup", onUp);
        };
        vp.addEventListener("pointermove", onMove);
        vp.addEventListener("pointerup", onUp);
        return;
      }

      // Marquee box selection
      const rect = vp.getBoundingClientRect();
      const sx = ev.clientX - rect.left;
      const sy = ev.clientY - rect.top;
      const marq = $("marquee");
      if (!ev.shiftKey && !ev.metaKey && !ev.ctrlKey) {
        state.selected.clear();
        reflectSelectionUI();
      }
      const prior = new Set(state.selected);
      vp.setPointerCapture(ev.pointerId);

      const onMove = (mev) => {
        const cx = mev.clientX - rect.left;
        const cy = mev.clientY - rect.top;
        const x1 = Math.min(sx, cx), y1 = Math.min(sy, cy);
        const w = Math.abs(cx - sx), h = Math.abs(cy - sy);
        if (w < 4 && h < 4) return;
        marq.hidden = false;
        marq.style.left = `${x1}px`; marq.style.top = `${y1}px`;
        marq.style.width = `${w}px`; marq.style.height = `${h}px`;

        const wx1 = (x1 - state.panX) / state.zoom;
        const wy1 = (y1 - state.panY) / state.zoom;
        const wx2 = (x1 + w - state.panX) / state.zoom;
        const wy2 = (y1 + h - state.panY) / state.zoom;

        const next = new Set(prior);
        allEntries().forEach((entry) => {
          const l = layoutOf(entry.id);
          if (l.x < wx2 && l.x + l.w > wx1 && l.y < wy2 && l.y + l.h > wy1) {
            next.add(entry.id);
          }
        });
        state.selected = next;
        reflectSelectionUI();
      };

      const onUp = () => {
        marq.hidden = true;
        vp.removeEventListener("pointermove", onMove);
        vp.removeEventListener("pointerup", onUp);
      };
      vp.addEventListener("pointermove", onMove);
      vp.addEventListener("pointerup", onUp);
    });

    vp.addEventListener("contextmenu", (ev) => {
      if (ev.target.closest(".c-card, .sec-frame")) return;
      ev.preventDefault();
      const pt = screenToCanvas(ev.clientX, ev.clientY);
      openCanvasContextMenu(ev.clientX, ev.clientY, snap(pt.x), snap(pt.y));
    });

    // Drag-and-drop onto canvas (from sidebar or external OS files/text)
    const stage = $("main-stage");
    stage.addEventListener("dragover", (ev) => {
      ev.preventDefault();
      if (!ev.dataTransfer.types.includes("application/x-yuos-card")) {
        $("drop-overlay").hidden = false;
      }
    });
    stage.addEventListener("dragleave", (ev) => {
      if (!stage.contains(ev.relatedTarget)) $("drop-overlay").hidden = true;
    });
    stage.addEventListener("drop", async (ev) => {
      ev.preventDefault();
      $("drop-overlay").hidden = true;
      const pt = screenToCanvas(ev.clientX, ev.clientY);
      const x = snap(pt.x - 130), y = snap(pt.y - 60);

      const internalId = ev.dataTransfer.getData("application/x-yuos-card");
      if (internalId) {
        state.overview.layout[internalId] = { ...layoutOf(internalId), x, y };
        renderCanvas();
        await call("layout_save", { space: state.space, updates: JSON.stringify([{ id: internalId, x, y }]) });
        return;
      }

      const uriList = ev.dataTransfer.getData("text/uri-list");
      if (uriList) {
        const lines = uriList.split(/\r?\n/).filter((l) => l && !l.startsWith("#"));
        for (const u of lines) {
          if (u.startsWith("file://")) {
            const path = decodeURIComponent(u.slice(7));
            try { await call("add", { space: state.space, kind: "file", ref: path, x, y }); }
            catch (err) { showError(err); }
          }
        }
        await refresh();
        return;
      }

      const plain = ev.dataTransfer.getData("text/plain");
      if (plain && plain.trim()) {
        const trimmed = plain.trim();
        if (trimmed.startsWith("/")) {
          try {
            await call("add", { space: state.space, kind: "file", ref: trimmed, x, y });
            await refresh();
            return;
          } catch {}
        }
        await createArtifact("note", trimmed.split("\n")[0].slice(0, 48) || "Clipped note", trimmed, x, y, false);
      }
    });
  }

  /* Create Deliverables & Tidy Layout */
  async function createArtifact(kind, defaultTitle, content, x, y, openAfter) {
    const vp = $("canvas-viewport").getBoundingClientRect();
    const center = screenToCanvas(vp.left + vp.width / 2, vp.top + vp.height / 2);
    const px = x !== undefined ? x : snap(center.x - 138 + (Math.random() * 48 - 24));
    const py = y !== undefined ? y : snap(center.y - 96 + (Math.random() * 48 - 24));
    try {
      const created = await call("artifact_save", {
        space: state.space, kind, title: defaultTitle, content: content || "", x: px, y: py,
      });
      await refresh();
      state.selected = new Set([created.id]);
      reflectSelectionUI();
      if (openAfter) await openInStage(created.id);
    } catch (err) { showError(err); }
  }

  async function tidyCards(onlySelected) {
    const targets = (onlySelected && state.selected.size > 1
      ? allEntries().filter((e) => state.selected.has(e.id))
      : allEntries().filter(matchesFilter)
    ).sort(compareEntries);
    if (!targets.length) return;
    const cols = Math.max(2, Math.min(4, Math.ceil(Math.sqrt(targets.length))));
    const startX = onlySelected
      ? Math.min(...targets.map((e) => layoutOf(e.id).x))
      : 96;
    const startY = onlySelected
      ? Math.min(...targets.map((e) => layoutOf(e.id).y))
      : 104;
    const updates = targets.map((entry, i) => {
      const col = i % cols;
      const row = Math.floor(i / cols);
      const x = snap(startX + col * 308);
      const y = snap(startY + row * 236);
      state.overview.layout[entry.id] = { ...layoutOf(entry.id), x, y };
      return { id: entry.id, x, y };
    });
    renderCanvas();
    try {
      await call("layout_save", { space: state.space, updates: JSON.stringify(updates) });
      notice("Arranged neatly");
    } catch (err) { showError(err); }
  }

  async function groupSelectionInSection() {
    const ids = Array.from(state.selected);
    if (!ids.length) return;
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    ids.forEach((id) => {
      const l = layoutOf(id);
      minX = Math.min(minX, l.x); minY = Math.min(minY, l.y);
      maxX = Math.max(maxX, l.x + l.w); maxY = Math.max(maxY, l.y + l.h);
    });
    const pad = 28;
    try {
      const sec = await call("section_save", {
        space: state.space,
        title: `Workstream ${(state.overview?.sections?.length || 0) + 1}`,
        color: SEC_COLORS[(state.overview?.sections?.length || 0) % SEC_COLORS.length],
        x: snap(minX - pad), y: snap(minY - pad),
        w: snap(maxX - minX + pad * 2), h: snap(maxY - minY + pad * 2),
      });
      const updates = ids.map((id) => ({ id, section_id: sec.id }));
      await call("layout_save", { space: state.space, updates: JSON.stringify(updates) });
      await refresh();
    } catch (err) { showError(err); }
  }

  async function toggleAiAccess(ids, enable) {
    const updates = ids.map((id) => ({ id, ai_enabled: enable }));
    try {
      await call("layout_save", { space: state.space, updates: JSON.stringify(updates) });
      await refresh();
      notice(enable ? "AI reading enabled" : "Excluded from AI context");
    } catch (err) { showError(err); }
  }

  /* Right-Click Context Menus */
  function positionMenu(menu, clientX, clientY) {
    menu.hidden = false;
    const rect = menu.getBoundingClientRect();
    const x = Math.min(clientX, window.innerWidth - rect.width - 8);
    const y = Math.min(clientY, window.innerHeight - rect.height - 8);
    menu.style.left = `${Math.max(8, x)}px`;
    menu.style.top = `${Math.max(8, y)}px`;
  }

  function ctxItem(label, iconName, action, danger) {
    const btn = el("button", null, `pop-item${danger ? " danger" : ""}`);
    btn.type = "button";
    if (iconName) btn.append(svgIcon(iconName, "xs"));
    btn.append(el("span", label, "pop-label"));
    btn.onclick = () => {
      closeAllMenus();
      action();
    };
    return btn;
  }

  function openCardContextMenu(clientX, clientY, entry) {
    closeAllMenus();
    const menu = $("ctx-menu");
    menu.replaceChildren();
    const ids = Array.from(state.selected.size ? state.selected : [entry.id]);
    const multi = ids.length > 1;
    const l = layoutOf(entry.id);

    if (!multi) {
      menu.append(ctxItem("Open in workspace", "open", () => openInStage(entry.id)));
      const extTarget = externalTargetFor(entry);
      if (extTarget) {
        menu.append(ctxItem(`Open in ${APP_LABELS[extTarget]}`, "open", () => launchExternal(extTarget, entry.ref || "")));
      }
      menu.append(el("div", null, "pop-sep"));
    }

    menu.append(
      ctxItem(multi ? `Ask AI about ${ids.length} items` : "Ask AI about this", "spark", () => {
        ensureAiDrawerOpen();
        $("prompt").focus();
      }),
      ctxItem("Draft slide deck from selection", "deck", () => quickAiGenerate("deck", `Build a slide deck from the selected materials.`)),
      ctxItem("Write summary doc from selection", "doc", () => quickAiGenerate("doc", `Write a structured project document from the selected materials.`)),
      el("div", null, "pop-sep")
    );

    if (!entry.readonly) {
      menu.append(ctxItem("Edit tags…", "tag", () => openTagsDialog(entry)));
      const swatchBar = el("div", null, "ctx-swatch-bar");
      const quickLabels = {
        blue: "In Progress", green: "Approved", amber: "Review",
        red: "Priority", purple: "Design", teal: "Research",
      };
      ["blue", "green", "amber", "red", "purple", "teal"].forEach((col) => {
        const dot = el("button", null, `swatch-dot ${col}`);
        dot.type = "button";
        dot.title = `Tag: ${quickLabels[col]}`;
        dot.onclick = async () => {
          closeAllMenus();
          for (const id of ids) {
            const target = findEntry(id);
            if (!target || target.readonly) continue;
            const set = new Set(target.tags || []);
            const lbl = quickLabels[col];
            if (set.has(lbl)) set.delete(lbl);
            else set.add(lbl);
            await call("tag", { space: state.space, id, tags: Array.from(set).join(", "), color: col });
          }
          await refresh();
        };
        swatchBar.append(dot);
      });
      menu.append(swatchBar);
    }

    if (state.view === "canvas") {
      menu.append(ctxItem("Group in section", "section", () => groupSelectionInSection()));
    }

    const aiAllowed = l.ai_enabled !== false;
    menu.append(
      ctxItem(aiAllowed ? "Exclude from AI context" : "Allow AI to read", aiAllowed ? "lock" : "unlock", () => {
        toggleAiAccess(ids, !aiAllowed);
      }),
      el("div", null, "pop-sep"),
      ctxItem(multi ? `Remove ${ids.length} items` : "Remove from workspace", "trash", () => removeItems(ids), true)
    );

    positionMenu(menu, clientX, clientY);
  }

  function openCanvasContextMenu(clientX, clientY, cx, cy) {
    closeAllMenus();
    const menu = $("ctx-menu");
    menu.replaceChildren(
      ctxItem("New document", "doc", () => createArtifact("doc", "Untitled document", "", cx, cy, true)),
      ctxItem("New slide deck", "deck", () => createArtifact("deck", "Project deck", "", cx, cy, true)),
      ctxItem("New spreadsheet", "sheet", () => createArtifact("sheet", "Project sheet", "", cx, cy, true)),
      ctxItem("New checklist", "checklist", () => createArtifact("widget", "Action checklist", "", cx, cy, false)),
      ctxItem("New sticky note", "note", () => createArtifact("note", "Quick note", "", cx, cy, true)),
      ctxItem("New section frame", "section", async () => {
        await call("section_save", {
          space: state.space,
          title: `Section ${(state.overview?.sections?.length || 0) + 1}`,
          color: SEC_COLORS[(state.overview?.sections?.length || 0) % SEC_COLORS.length],
          x: cx, y: cy, w: 560, h: 380,
        });
        await refresh();
      }),
      el("div", null, "pop-sep"),
      ctxItem("Import files, mail, or events…", "plus", () => openImportDialog("file")),
      ctxItem("Tidy canvas", "sheet", () => tidyCards(false)),
      ctxItem("Fit to screen", "open", () => fitCanvas())
    );
    positionMenu(menu, clientX, clientY);
  }

  function openSectionContextMenu(clientX, clientY, sec) {
    closeAllMenus();
    const menu = $("ctx-menu");
    menu.replaceChildren(
      ctxItem("Rename section…", "doc", () => promptRenameSection(sec)),
      ctxItem("Select cards in section", "check", () => {
        const inside = allEntries().filter((e) => {
          const l = layoutOf(e.id);
          return l.section_id === sec.id || findContainingSection(l.x + l.w / 2, l.y + l.h / 2) === sec.id;
        });
        state.selected = new Set(inside.map((e) => e.id));
        reflectSelectionUI();
      })
    );
    const bar = el("div", null, "ctx-swatch-bar");
    SEC_COLORS.forEach((c) => {
      const dot = el("button", null, `swatch-dot ${c}${sec.color === c ? " selected" : ""}`);
      dot.type = "button";
      dot.onclick = async () => {
        closeAllMenus();
        await call("section_save", {
          space: state.space, id: sec.id, title: sec.title, color: c,
          x: sec.x, y: sec.y, w: sec.w, h: sec.h,
        });
        await refresh();
      };
      bar.append(dot);
    });
    menu.append(
      bar,
      el("div", null, "pop-sep"),
      ctxItem("Delete section frame", "trash", async () => {
        await call("section_delete", { space: state.space, id: sec.id });
        await refresh();
      }, true)
    );
    positionMenu(menu, clientX, clientY);
  }

  function openTagColorMenu(clientX, clientY, tagName) {
    closeAllMenus();
    const menu = $("ctx-menu");
    menu.replaceChildren(el("div", `Color · ${tagName}`, "pop-sec-label"));
    const bar = el("div", null, "ctx-swatch-bar");
    TAG_COLORS.forEach((c) => {
      const dot = el("button", null, `swatch-dot ${c}${tagColor(tagName) === c ? " selected" : ""}`);
      dot.type = "button";
      dot.onclick = async () => {
        closeAllMenus();
        await call("tag_color", { space: state.space, tag: tagName, color: c });
        await refresh();
      };
      bar.append(dot);
    });
    menu.append(bar);
    positionMenu(menu, clientX, clientY);
  }

  async function promptRenameSection(sec) {
    const next = window.prompt("Section title", sec.title);
    if (!next || !next.trim()) return;
    try {
      await call("section_save", {
        space: state.space, id: sec.id, title: next.trim(), color: sec.color,
        x: sec.x, y: sec.y, w: sec.w, h: sec.h,
      });
      await refresh();
    } catch (err) { showError(err); }
  }

  function externalTargetFor(entry) {
    if (entry.kind === "mail") return "mail";
    if (entry.kind === "event") return "calendar";
    const sub = entry.subtype || entry.kind;
    if (sub === "doc") return "wordcraft";
    if (sub === "deck") return "deckcraft";
    if (sub === "sheet") return "gridcraft";
    if (sub === "code") return "editor";
    if (entry.kind === "file") return "files";
    return "";
  }

  async function launchExternal(target, path) {
    try {
      await call("launch_external", { target, path: path || "" });
      notice(`Opened ${APP_LABELS[target] || target}`);
    } catch (err) { showError(err); }
  }

  async function removeItems(ids) {
    try {
      for (const id of ids) {
        await call("remove", { space: state.space, id });
        state.selected.delete(id);
        closeStageTab(id);
      }
      await refresh();
      notice(ids.length > 1 ? `Removed ${ids.length} items` : "Removed from workspace");
    } catch (err) { showError(err); }
  }

  /* Split Stage (In-Canvas Opening & Editing) */
  function autoArrangePanelsForStage() {
    if (window.innerWidth < 1260) {
      $("navigator").classList.add("collapsed");
      $("ai-drawer").classList.add("collapsed");
      $("toggle-ai").classList.remove("active-toggle");
    }
    const stage = $("split-stage");
    const targetW = Math.max(280, Math.min(540, Math.round(window.innerWidth * 0.54)));
    stage.style.width = `${targetW}px`;
    requestAnimationFrame(() => fitCanvas());
  }

  async function openInStage(id) {
    const existing = state.openTabs.find((t) => t.id === id);
    if (existing) {
      state.activeTab = id;
      autoArrangePanelsForStage();
      renderSplitStage();
      return;
    }
    try {
      const data = await call("open_item", { space: state.space, id });
      state.openTabs.push({
        id,
        data,
        dirty: false,
        docMode: window.innerWidth < 1100 ? "edit" : "split",
        slideIdx: 0,
      });
      state.activeTab = id;
      autoArrangePanelsForStage();
      renderSplitStage();
    } catch (err) { showError(err); }
  }

  function closeStageTab(id) {
    const idx = state.openTabs.findIndex((t) => t.id === id);
    if (idx === -1) return;
    state.openTabs.splice(idx, 1);
    if (state.activeTab === id) {
      state.activeTab = state.openTabs[Math.max(0, idx - 1)]?.id || "";
    }
    renderSplitStage();
  }

  function renderMarkdownHtml(md) {
    const esc = (s) => String(s)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    const lines = String(md || "").split("\n");
    const out = [];
    let inCode = false;
    let inList = false;
    for (const raw of lines) {
      if (raw.startsWith("```")) {
        if (inList) { out.push("</ul>"); inList = false; }
        out.push(inCode ? "</code></pre>" : "<pre><code>");
        inCode = !inCode;
        continue;
      }
      if (inCode) { out.push(esc(raw)); continue; }
      const trimmed = raw.trim();
      if (!trimmed) {
        if (inList) { out.push("</ul>"); inList = false; }
        continue;
      }
      const inline = (txt) => esc(txt)
        .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
        .replace(/`([^`]+)`/g, "<code>$1</code>");
      if (trimmed.startsWith("### ")) out.push(`<h3>${inline(trimmed.slice(4))}</h3>`);
      else if (trimmed.startsWith("## ")) out.push(`<h2>${inline(trimmed.slice(3))}</h2>`);
      else if (trimmed.startsWith("# ")) out.push(`<h1>${inline(trimmed.slice(2))}</h1>`);
      else if (/^[-*]\s+/.test(trimmed)) {
        if (!inList) { out.push("<ul>"); inList = true; }
        out.push(`<li>${inline(trimmed.replace(/^[-*]\s+/, ""))}</li>`);
      } else {
        if (inList) { out.push("</ul>"); inList = false; }
        out.push(`<p>${inline(trimmed)}</p>`);
      }
    }
    if (inList) out.push("</ul>");
    if (inCode) out.push("</code></pre>");
    return out.join("\n");
  }

  function renderSplitStage() {
    const stage = $("split-stage");
    if (!state.openTabs.length) {
      stage.hidden = true;
      return;
    }
    stage.hidden = false;
    const tabsEl = $("stage-tabs");
    const actEl = $("stage-actions");
    const bodyEl = $("stage-body");
    tabsEl.replaceChildren();
    actEl.replaceChildren();
    bodyEl.replaceChildren();

    state.openTabs.forEach((tab) => {
      const btn = el("button", null, `stage-tab${tab.id === state.activeTab ? " active" : ""}`);
      btn.type = "button";
      btn.append(
        typeGlyph(tab.data.subtype || tab.data.viewer, true),
        el("span", `${tab.data.title}${tab.dirty ? " •" : ""}`, "stage-tab-title")
      );
      const closeIcon = el("span", "×");
      closeIcon.onclick = (ev) => { ev.stopPropagation(); closeStageTab(tab.id); };
      btn.append(closeIcon);
      btn.onclick = () => { state.activeTab = tab.id; renderSplitStage(); };
      tabsEl.append(btn);
    });

    const active = state.openTabs.find((t) => t.id === state.activeTab) || state.openTabs[0];
    if (!active) return;
    const d = active.data;

    if (d.external_app) {
      const extBtn = el("button", null, "btn subtle");
      extBtn.type = "button";
      extBtn.append(svgIcon("open", "xs"), el("span", APP_LABELS[d.external_app] || d.external_app));
      extBtn.onclick = () => launchExternal(d.external_app, d.path || "");
      actEl.append(extBtn);
    }

    // Viewer dispatch
    if (d.viewer === "doc" || d.viewer === "note" || d.viewer === "code") {
      renderDocOrCodeStage(active, bodyEl, actEl);
    } else if (d.viewer === "deck") {
      renderDeckStage(active, bodyEl, actEl);
    } else if (d.viewer === "sheet") {
      renderSheetStage(active, bodyEl, actEl);
    } else if (d.viewer === "widget") {
      renderWidgetStage(active, bodyEl, actEl);
    } else if (d.viewer === "image") {
      const wrap = el("div", null, "image-stage");
      if (d.data_url) {
        const img = el("img");
        img.src = d.data_url;
        img.alt = d.title;
        wrap.append(img);
      } else {
        wrap.append(el("div", d.path, "nav-empty"));
      }
      bodyEl.append(wrap);
    } else if (d.viewer === "folder") {
      renderFolderStage(active, bodyEl);
    } else if (d.viewer === "mail") {
      renderMailStage(active, bodyEl, actEl);
    } else if (d.viewer === "event") {
      renderEventStage(active, bodyEl, actEl);
    } else {
      const scroll = el("div", null, "reader-scroll");
      scroll.append(
        el("h2", d.title),
        el("p", d.path || "", "c-meta"),
        el("pre", d.body || "Binary file — open in system application to view full layout.", "mail-body")
      );
      bodyEl.append(scroll);
    }
  }

  function renderDocOrCodeStage(tab, bodyEl, actEl) {
    const d = tab.data;
    const isCode = d.viewer === "code";

    const saveCurrent = async () => {
      try {
        if (d.is_file) {
          await call("save_file", { space: state.space, path: d.path, content: d.body || "" });
        } else if (d.viewer === "note") {
          await call("note_save", { space: state.space, id: d.id, title: d.title, body: d.body || "" });
        } else {
          await call("artifact_save", { space: state.space, kind: "doc", id: d.id, title: d.title, content: d.body || "" });
        }
        tab.dirty = false;
        await refresh();
        renderSplitStage();
        notice("Saved");
      } catch (err) { showError(err); }
    };

    if (!d.is_file && d.viewer === "doc") {
      const expBtn = el("button", "Export", "btn subtle");
      expBtn.type = "button";
      expBtn.onclick = () => openExportDialog(d.title, d.body || "", ".md");
      actEl.prepend(expBtn);
    }
    if (d.editable) {
      const saveBtn = el("button", null, "btn primary");
      saveBtn.type = "button";
      saveBtn.append(svgIcon("save", "xs"), el("span", "Save"));
      saveBtn.onclick = saveCurrent;
      actEl.append(saveBtn);
    }

    if (!isCode) {
      const bar = el("div", null, "editor-bar");
      if (d.editable) {
        [
          ["H1", "# "], ["H2", "## "], ["B", "**bold**"], ["List", "- "], ["Task", "- [ ] "],
        ].forEach(([lbl, snippet]) => {
          const b = el("button", lbl, "fmt-btn");
          b.type = "button";
          b.onclick = () => {
            d.body = `${d.body || ""}${d.body ? "\n" : ""}${snippet}`;
            tab.dirty = true;
            renderSplitStage();
          };
          bar.append(b);
        });
      }
      bar.append(el("span", null, "c-spacer"));
      ["edit", "split", "preview"].forEach((mode) => {
        if (!d.editable && mode !== "preview") return;
        const b = el("button", mode[0].toUpperCase() + mode.slice(1), `fmt-btn${tab.docMode === mode ? " active" : ""}`);
        b.type = "button";
        b.onclick = () => { tab.docMode = mode; renderSplitStage(); };
        bar.append(b);
      });
      bodyEl.append(bar);

      if (!d.is_file && d.editable) {
        const titleIn = el("input", null, "doc-title-input");
        titleIn.value = d.title;
        titleIn.oninput = () => { d.title = titleIn.value; tab.dirty = true; };
        bodyEl.append(titleIn);
      }
    }

    const panes = el("div", null, "doc-panes");
    const effectiveMode = !d.editable && !isCode ? "preview" : (isCode ? "edit" : tab.docMode);

    let previewEl = null;
    if (effectiveMode === "edit" || effectiveMode === "split") {
      const ta = el("textarea", null, `doc-textarea${isCode ? " mono" : ""}`);
      ta.value = d.body || "";
      ta.readOnly = !d.editable;
      ta.oninput = () => {
        d.body = ta.value;
        tab.dirty = true;
        if (previewEl) previewEl.innerHTML = renderMarkdownHtml(d.body);
      };
      panes.append(ta);
    }
    if (!isCode && (effectiveMode === "preview" || effectiveMode === "split")) {
      previewEl = el("div", null, "doc-preview");
      previewEl.innerHTML = renderMarkdownHtml(d.body || "");
      panes.append(previewEl);
    }
    bodyEl.append(panes);
  }

  function renderDeckStage(tab, bodyEl, actEl) {
    const d = tab.data;
    if (!Array.isArray(d.slides) || !d.slides.length) {
      d.slides = [{ id: "s1", layout: "cover", title: d.title, subtitle: "", bullets: [] }];
    }
    tab.slideIdx = Math.min(tab.slideIdx || 0, d.slides.length - 1);
    const current = d.slides[tab.slideIdx];

    if (d.editable) {
      const saveBtn = el("button", null, "btn primary");
      saveBtn.type = "button";
      saveBtn.append(svgIcon("save", "xs"), el("span", "Save"));
      saveBtn.onclick = async () => {
        try {
          await call("artifact_save", {
            space: state.space, kind: "deck", id: d.id, title: d.title,
            content: JSON.stringify({ theme: d.theme || "cobalt", slides: d.slides }),
          });
          tab.dirty = false;
          await refresh();
          renderSplitStage();
          notice("Deck saved");
        } catch (err) { showError(err); }
      };
      actEl.append(saveBtn);
    }

    const bar = el("div", null, "editor-bar");
    if (d.editable) {
      const addSlide = el("button", "+ Slide", "fmt-btn");
      addSlide.type = "button";
      addSlide.onclick = () => {
        d.slides.splice(tab.slideIdx + 1, 0, {
          id: `s-${Date.now()}`, layout: "bullets", title: "New slide", subtitle: "", bullets: ["Key point"],
        });
        tab.slideIdx += 1;
        tab.dirty = true;
        renderSplitStage();
      };
      const delSlide = el("button", null, "icon-btn xs");
      delSlide.type = "button";
      delSlide.title = "Delete slide";
      delSlide.append(svgIcon("trash", "xs"));
      delSlide.disabled = d.slides.length <= 1;
      delSlide.onclick = () => {
        if (d.slides.length <= 1) return;
        d.slides.splice(tab.slideIdx, 1);
        tab.slideIdx = Math.max(0, tab.slideIdx - 1);
        tab.dirty = true;
        renderSplitStage();
      };
      bar.append(addSlide, delSlide);

      const swatches = el("div", null, "ctx-swatch-bar");
      swatches.style.padding = "0 4px";
      DECK_THEMES.forEach((th) => {
        const dot = el("button", null, `swatch-dot ${th}${(d.theme || "cobalt") === th ? " selected" : ""}`);
        dot.type = "button";
        dot.title = th[0].toUpperCase() + th.slice(1);
        dot.onclick = () => { d.theme = th; tab.dirty = true; renderSplitStage(); };
        swatches.append(dot);
      });
      bar.append(swatches);
    }
    bar.append(el("span", null, "c-spacer"));
    const presBtn = el("button", null, "fmt-btn active");
    presBtn.type = "button";
    presBtn.append(svgIcon("play", "xs"), el("span", "Present"));
    presBtn.onclick = () => startPresentation(d.title, d.slides, d.theme || "cobalt", tab.slideIdx);
    bar.append(presBtn);
    bodyEl.append(bar);

    const studio = el("div", null, "deck-studio");
    const rail = el("div", null, "deck-rail");
    d.slides.forEach((sl, idx) => {
      const th = el("button", null, `slide-thumb${idx === tab.slideIdx ? " active" : ""}`);
      th.type = "button";
      th.draggable = Boolean(d.editable);
      th.append(el("span", String(idx + 1), "slide-thumb-num"), el("span", sl.title || "Untitled", "slide-thumb-title"));
      th.onclick = () => { tab.slideIdx = idx; renderSplitStage(); };
      th.ondragstart = (ev) => ev.dataTransfer.setData("text/plain", String(idx));
      th.ondragover = (ev) => ev.preventDefault();
      th.ondrop = (ev) => {
        ev.preventDefault();
        const from = Number(ev.dataTransfer.getData("text/plain"));
        if (Number.isNaN(from) || from === idx) return;
        const [moved] = d.slides.splice(from, 1);
        d.slides.splice(idx, 0, moved);
        tab.slideIdx = idx;
        tab.dirty = true;
        renderSplitStage();
      };
      rail.append(th);
    });

    const canvasWrap = el("div", null, "deck-canvas-wrap");
    const stageOuter = el("div", null, "slide-stage-outer");
    const stageCard = el("div", null, `slide-stage ${d.theme || "cobalt"}`);

    const tIn = el("input", null, "slide-edit-title");
    tIn.value = current.title || "";
    tIn.placeholder = "Slide title";
    tIn.readOnly = !d.editable;
    tIn.oninput = () => { current.title = tIn.value; tab.dirty = true; };

    const sIn = el("input", null, "slide-edit-sub");
    sIn.value = current.subtitle || "";
    sIn.placeholder = "Subtitle";
    sIn.readOnly = !d.editable;
    sIn.oninput = () => { current.subtitle = sIn.value; tab.dirty = true; };

    const bIn = el("textarea", null, "slide-edit-bullets");
    bIn.value = (current.bullets || []).join("\n");
    bIn.placeholder = "One bullet point per line…";
    bIn.readOnly = !d.editable;
    bIn.oninput = () => {
      current.bullets = bIn.value.split("\n").filter((l) => l.trim().length > 0);
      tab.dirty = true;
    };

    stageCard.append(tIn, sIn, bIn);
    stageOuter.append(stageCard);
    canvasWrap.append(stageOuter);
    studio.append(rail, canvasWrap);
    bodyEl.append(studio);
  }

  function renderSheetStage(tab, bodyEl, actEl) {
    const d = tab.data;
    d.columns = d.columns?.length ? d.columns : ["Column 1", "Column 2"];
    d.rows = d.rows || [];

    const toCsv = () => {
      const delim = d.delimiter || ",";
      const esc = (v) => {
        const s = String(v ?? "");
        return s.includes(delim) || s.includes('"') || s.includes("\n") ? `"${s.replace(/"/g, '""')}"` : s;
      };
      return [d.columns.map(esc).join(delim), ...d.rows.map((r) => r.map(esc).join(delim))].join("\n");
    };

    if (d.editable) {
      const saveBtn = el("button", null, "btn primary");
      saveBtn.type = "button";
      saveBtn.append(svgIcon("save", "xs"), el("span", "Save"));
      saveBtn.onclick = async () => {
        try {
          if (d.is_file) {
            await call("save_file", { space: state.space, path: d.path, content: toCsv() });
          } else {
            await call("artifact_save", {
              space: state.space, kind: "sheet", id: d.id, title: d.title,
              content: JSON.stringify({ columns: d.columns, rows: d.rows }),
            });
          }
          tab.dirty = false;
          await refresh();
          renderSplitStage();
          notice("Table saved");
        } catch (err) { showError(err); }
      };
      actEl.append(saveBtn);

      const bar = el("div", null, "editor-bar");
      const addRow = el("button", "+ Row", "fmt-btn");
      addRow.type = "button";
      addRow.onclick = () => {
        d.rows.push(d.columns.map(() => ""));
        tab.dirty = true;
        renderSplitStage();
      };
      const addCol = el("button", "+ Column", "fmt-btn");
      addCol.type = "button";
      addCol.onclick = () => {
        d.columns.push(`Col ${d.columns.length + 1}`);
        d.rows.forEach((r) => r.push(""));
        tab.dirty = true;
        renderSplitStage();
      };
      const expCsv = el("button", "Export CSV", "fmt-btn");
      expCsv.type = "button";
      expCsv.onclick = () => openExportDialog(d.title, toCsv(), ".csv");
      bar.append(addRow, addCol, el("span", null, "c-spacer"), expCsv);
      bodyEl.append(bar);
    }

    const wrap = el("div", null, "sheet-wrap");
    const tbl = el("table", null, "sheet-grid");
    const thead = el("thead");
    const htr = el("tr");
    htr.append(el("th", "#", "row-idx"));
    d.columns.forEach((col, ci) => {
      const th = el("th");
      const inp = el("input", null, "sheet-cell");
      inp.value = col;
      inp.readOnly = !d.editable;
      inp.oninput = () => { d.columns[ci] = inp.value; tab.dirty = true; };
      th.append(inp);
      htr.append(th);
    });
    thead.append(htr);

    const tbody = el("tbody");
    d.rows.forEach((row, ri) => {
      const tr = el("tr");
      tr.append(el("td", String(ri + 1), "row-idx"));
      d.columns.forEach((_, ci) => {
        const td = el("td");
        const inp = el("input", null, "sheet-cell");
        inp.value = row[ci] ?? "";
        inp.readOnly = !d.editable;
        inp.oninput = () => { row[ci] = inp.value; tab.dirty = true; };
        td.append(inp);
        tr.append(td);
      });
      tbody.append(tr);
    });
    tbl.append(thead, tbody);
    wrap.append(tbl);
    bodyEl.append(wrap);
  }

  function renderWidgetStage(tab, bodyEl, actEl) {
    const d = tab.data;
    d.entries = d.entries || [];

    const saveWidget = async () => {
      try {
        await call("artifact_save", {
          space: state.space, kind: "widget", id: d.id, title: d.title,
          content: JSON.stringify({ widget_type: d.widget_type || "checklist", entries: d.entries }),
        });
        tab.dirty = false;
        await refresh();
        renderSplitStage();
        notice("Saved");
      } catch (err) { showError(err); }
    };

    const saveBtn = el("button", "Save", "btn primary");
    saveBtn.type = "button";
    saveBtn.onclick = saveWidget;
    actEl.append(saveBtn);

    const scroll = el("div", null, "reader-scroll");
    const titleIn = el("input", null, "doc-title-input");
    titleIn.style.padding = "0 0 12px";
    titleIn.value = d.title;
    titleIn.oninput = () => { d.title = titleIn.value; tab.dirty = true; };
    scroll.append(titleIn);

    d.entries.forEach((item, idx) => {
      const row = el("div", null, "cand-row");
      const cb = el("input");
      cb.type = "checkbox";
      cb.checked = Boolean(item.done);
      cb.onchange = () => { item.done = cb.checked; tab.dirty = true; };

      const txt = el("input", null, "text-input");
      txt.style.flex = "1";
      txt.value = item.text || "";
      txt.oninput = () => { item.text = txt.value; tab.dirty = true; };

      const syncTodo = el("button", "+ Calendar", "btn subtle");
      syncTodo.type = "button";
      syncTodo.onclick = async () => {
        try {
          await call("execute_action", {
            space: state.space, action: "calendar_task",
            payload: JSON.stringify({ title: item.text, due: item.due || "" }),
          });
          notice("Added to Calendar tasks");
        } catch (err) { showError(err); }
      };

      const del = el("button", null, "icon-btn xs");
      del.type = "button";
      del.append(svgIcon("trash", "xs"));
      del.onclick = () => { d.entries.splice(idx, 1); tab.dirty = true; renderSplitStage(); };

      row.append(cb, txt, syncTodo, del);
      scroll.append(row);
    });

    const addBtn = el("button", "+ Add item", "btn subtle");
    addBtn.type = "button";
    addBtn.style.marginTop = "10px";
    addBtn.onclick = () => {
      d.entries.push({ id: `t-${Date.now()}`, text: "", done: false, due: "" });
      tab.dirty = true;
      renderSplitStage();
    };
    scroll.append(addBtn);
    bodyEl.append(scroll);
  }

  function renderFolderStage(tab, bodyEl) {
    const d = tab.data;
    if (d.path && Array.isArray(d.entries)) {
      state.folderEntries.set(d.path, d.entries);
    }
    const scroll = el("div", null, "reader-scroll");
    scroll.append(el("div", d.path, "c-meta"));
    const treeWrap = el("div", null, "nav-list");
    treeWrap.style.marginTop = "10px";
    const entries = d.entries || [];
    if (!entries.length) {
      treeWrap.append(el("div", "Empty folder", "nav-empty"));
    } else {
      entries.forEach((entry) => {
        const subId = `path:${entry.path}`;
        if (entry.directory) {
          const isOpen = state.expandedFolders.has(entry.path);
          const node = el("div", null, "nav-node");
          const row = el("div", null, "cand-row");
          row.style.cursor = "pointer";
          const main = el("div", null, "cand-main");
          const twisty = el("span", null, `nav-twisty${isOpen ? " open" : ""}`);
          twisty.append(svgIcon("chevron", "xs"));
          const txt = el("div", null, "cand-text");
          txt.append(el("b", entry.name), el("span", "Folder"));
          main.append(twisty, typeGlyph("folder", false), txt);

          const pinBtn = el("button", "Pin to canvas", "btn subtle");
          pinBtn.type = "button";
          pinBtn.onclick = async (ev) => {
            ev.stopPropagation();
            try {
              await call("add", { space: state.space, kind: "file", ref: entry.path });
              await refresh();
              notice(`Pinned ${entry.name}`);
            } catch (err) { showError(err); }
          };

          row.onclick = async () => {
            if (state.expandedFolders.has(entry.path)) {
              state.expandedFolders.delete(entry.path);
              renderSplitStage();
            } else {
              state.expandedFolders.add(entry.path);
              renderSplitStage();
              try {
                await ensureFolderLoaded(entry.path);
                renderSplitStage();
              } catch (err) { showError(err); }
            }
          };
          row.append(main, pinBtn);
          node.append(row);
          if (isOpen) {
            node.append(renderFolderSubtree(entry.path, 1, "stage"));
          }
          treeWrap.append(node);
        } else {
          const row = el("div", null, "cand-row");
          row.style.cursor = "pointer";
          const main = el("div", null, "cand-main");
          const txt = el("div", null, "cand-text");
          txt.append(el("b", entry.name), el("span", formatSize(entry.size) || (entry.subtype || "File")));
          main.append(el("span", null, "nav-twisty-spacer"), typeGlyph(entry.subtype, false), txt);

          const pinBtn = el("button", "Pin to canvas", "btn subtle");
          pinBtn.type = "button";
          pinBtn.onclick = async (ev) => {
            ev.stopPropagation();
            try {
              const added = await call("add", { space: state.space, kind: "file", ref: entry.path });
              await refresh();
              await openInStage(added.id);
            } catch (err) { showError(err); }
          };

          row.onclick = () => openInStage(subId);
          row.append(main, pinBtn);
          treeWrap.append(row);
        }
      });
    }
    scroll.append(treeWrap);
    bodyEl.append(scroll);
  }

  function renderMailStage(tab, bodyEl, actEl) {
    const d = tab.data;
    const replyBtn = el("button", null, "btn primary");
    replyBtn.type = "button";
    replyBtn.append(svgIcon("spark", "xs"), el("span", "Draft reply"));
    replyBtn.onclick = () => {
      state.selected = new Set([d.id]);
      reflectSelectionUI();
      quickAiGenerate("email", `Draft a concise reply to "${d.title}" from ${d.from}.`);
    };
    actEl.prepend(replyBtn);

    const scroll = el("div", null, "reader-scroll");
    const head = el("div", null, "mail-header-card");
    head.append(
      el("div", d.title, "mail-subject"),
      el("div", null, "mail-meta-line")
    );
    head.lastChild.append(el("span", `From: ${d.from || "—"}`), el("span", formatRelDate(d.date)));
    if (d.to) head.append(el("div", `To: ${d.to}`, "c-meta"));
    scroll.append(head, el("div", d.body || "", "mail-body"));
    bodyEl.append(scroll);
  }

  function renderEventStage(tab, bodyEl, actEl) {
    const d = tab.data;
    const todoBtn = el("button", "Prep checklist", "btn subtle");
    todoBtn.type = "button";
    todoBtn.onclick = () => {
      state.selected = new Set([d.id]);
      reflectSelectionUI();
      quickAiGenerate("checklist", `Create a preparation checklist for "${d.title}".`);
    };
    actEl.prepend(todoBtn);

    const scroll = el("div", null, "reader-scroll");
    const head = el("div", null, "mail-header-card");
    head.append(
      el("div", d.title, "mail-subject"),
      el("div", [d.start, d.end].filter(Boolean).join(" → "), "c-meta")
    );
    if (d.location) head.append(el("div", `Location: ${d.location}`, "c-meta"));
    scroll.append(head, el("div", d.description || "No additional notes.", "mail-body"));
    bodyEl.append(scroll);
  }

  /* Fullscreen Slide Presenter */
  function startPresentation(title, slides, theme, startIdx) {
    state.presSlides = slides;
    state.presTheme = theme;
    state.presIdx = startIdx || 0;
    $("presenter-title").textContent = title;
    $("presenter").hidden = false;
    renderPresenterSlide();
  }

  function renderPresenterSlide() {
    const slides = state.presSlides;
    if (!slides.length) return;
    state.presIdx = Math.max(0, Math.min(state.presIdx, slides.length - 1));
    $("pres-index").textContent = `${state.presIdx + 1} / ${slides.length}`;
    const sl = slides[state.presIdx];
    const stage = $("presenter-stage");
    stage.replaceChildren();
    const card = el("div", null, `slide-stage ${state.presTheme}`);
    card.append(el("h1", sl.title || ""));
    if (sl.subtitle) card.append(el("p", sl.subtitle, "slide-edit-sub"));
    if (sl.bullets?.length) {
      const ul = el("ul");
      sl.bullets.forEach((b) => ul.append(el("li", b)));
      card.append(ul);
    }
    stage.append(card);
  }

  /* Scoped AI Drawer & Structured Action Proposals */
  function ensureAiDrawerOpen() {
    $("ai-drawer").classList.remove("collapsed");
    $("toggle-ai").classList.add("active-toggle");
  }

  function renderAiContextStrip() {
    const strip = $("context-strip");
    strip.replaceChildren();
    if (!state.overview) return;
    if (state.selected.size > 0) {
      Array.from(state.selected).slice(0, 4).forEach((id) => {
        const entry = findEntry(id);
        if (!entry) return;
        const pill = el("span", `@${entry.title}`, "ctx-pill");
        strip.append(pill);
      });
      if (state.selected.size > 4) strip.append(el("span", `+${state.selected.size - 4}`));
    } else {
      const readable = allEntries().filter((e) => layoutOf(e.id).ai_enabled !== false).length;
      strip.append(el("span", `Project scope · ${readable} items`));
    }
  }

  function renderAiChatsSelect() {
    const chats = state.overview?.chats || [];
    const active = chats.find((c) => c.id === state.chat);
    $("chat-select-label").textContent = active ? active.title : "New conversation";
    $("del-chat-btn").hidden = !state.chat;

    const menu = $("chat-select-menu");
    menu.replaceChildren();
    const newBtn = el("button", null, `pop-item${!state.chat ? " selected" : ""}`);
    newBtn.type = "button";
    newBtn.append(svgIcon("plus", "xs"), el("span", "New conversation", "pop-label"));
    if (!state.chat) newBtn.append(svgIcon("check", "xs"));
    newBtn.onclick = () => {
      closeAllMenus();
      state.chat = "";
      state.messages = [];
      renderAiChatsSelect();
      renderAiMessages();
      $("prompt").focus();
    };
    menu.append(newBtn);

    if (chats.length) {
      menu.append(el("div", null, "pop-sep"));
      chats.forEach((c) => {
        const isCur = c.id === state.chat;
        const btn = el("button", null, `pop-item${isCur ? " selected" : ""}`);
        btn.type = "button";
        btn.append(el("span", c.title, "pop-label"));
        if (isCur) btn.append(svgIcon("check", "xs"));
        btn.onclick = async () => {
          closeAllMenus();
          if (isCur) return;
          state.chat = c.id;
          renderAiChatsSelect();
          try {
            state.messages = (await call("messages", { chat: c.id })).messages;
            renderAiMessages();
          } catch (err) { showError(err); }
        };
        menu.append(btn);
      });
    }
  }

  function renderAiMessages() {
    const box = $("ai-messages");
    box.replaceChildren();
    if (!state.messages.length) {
      const grid = el("div", null, "ai-starter-grid");
      [
        ["Write brief", "doc", "Write a structured project brief based on this workspace."],
        ["Build slides", "deck", "Create a 5-slide executive presentation from this workspace."],
        ["Action checklist", "checklist", "Extract next actions and deadlines into a project checklist."],
        ["Draft email", "email", "Draft a concise stakeholder update email from these materials."],
      ].forEach(([title, mode, promptText]) => {
        const card = el("button", null, "starter-card");
        card.type = "button";
        card.append(el("b", title), el("span", TYPE_LABELS[mode] || mode));
        card.onclick = () => quickAiGenerate(mode, promptText);
        grid.append(card);
      });
      box.append(grid);
      return;
    }

    state.messages.forEach((msg) => {
      const wrap = el("div", null, `msg ${msg.role}`);
      const bubble = el("div", msg.pending ? "Thinking…" : msg.content, "msg-bubble");
      wrap.append(bubble);

      if (msg.role === "assistant" && !msg.pending) {
        (msg.proposals || []).forEach((prop) => {
          wrap.append(renderProposalCard(prop));
        });
        const actions = el("div", null, "msg-actions");
        const asDoc = el("button", "+ Doc on canvas", "ghost-chip");
        asDoc.type = "button";
        asDoc.onclick = () => createArtifact("doc", "AI Draft", msg.content, undefined, undefined, true);
        const saveFileBtn = el("button", "Save to Files", "ghost-chip");
        saveFileBtn.type = "button";
        saveFileBtn.onclick = () => openExportDialog("AI Draft", msg.content, ".md");
        actions.append(asDoc, saveFileBtn);
        wrap.append(actions);
      }
      box.append(wrap);
    });
    box.scrollTop = box.scrollHeight;
  }

  function renderProposalCard(prop) {
    const card = el("div", null, "proposal-card");
    const t = prop.type;

    if (t === "doc" || t === "deck" || t === "sheet" || t === "widget") {
      const head = el("div", null, "proposal-head");
      head.append(typeGlyph(t, true), el("span", prop.title || TYPE_LABELS[t]));
      const placeBtn = el("button", "Place on canvas & open", "btn primary");
      placeBtn.type = "button";
      placeBtn.onclick = async () => {
        const content = t === "doc"
          ? (prop.content || "")
          : t === "deck"
            ? JSON.stringify({ slides: prop.slides || [], theme: "cobalt" })
            : t === "sheet"
              ? JSON.stringify({ columns: prop.columns || [], rows: prop.rows || [] })
              : JSON.stringify({ widget_type: prop.widget_type || "checklist", entries: prop.entries || [] });
        await createArtifact(t, prop.title || "Untitled", content, undefined, undefined, true);
      };
      card.append(head, placeBtn);
      return card;
    }

    if (t === "email_draft") {
      const head = el("div", null, "proposal-head");
      head.append(typeGlyph("mail", true), el("span", "Email draft"));
      const toIn = el("input", null, "proposal-field");
      toIn.value = prop.to || ""; toIn.placeholder = "To";
      const subIn = el("input", null, "proposal-field");
      subIn.value = prop.subject || ""; subIn.placeholder = "Subject";
      const bodyIn = el("textarea", null, "proposal-field");
      bodyIn.rows = 3; bodyIn.value = prop.body || "";
      const confirmBtn = el("button", "Save draft to Yu Mail", "btn primary");
      confirmBtn.type = "button";
      confirmBtn.onclick = async () => {
        try {
          await call("execute_action", {
            space: state.space, action: "email_draft",
            payload: JSON.stringify({ to: toIn.value, subject: subIn.value, body: bodyIn.value }),
          });
          notice("Saved to Yu Mail drafts");
        } catch (err) { showError(err); }
      };
      card.append(head, toIn, subIn, bodyIn, confirmBtn);
      return card;
    }

    if (t === "calendar_event" || t === "calendar_task") {
      const isEvent = t === "calendar_event";
      const head = el("div", null, "proposal-head");
      head.append(typeGlyph(isEvent ? "event" : "checklist", true), el("span", isEvent ? "Calendar event" : "Task"));
      const titleIn = el("input", null, "proposal-field");
      titleIn.value = prop.title || "";
      const timeIn = el("input", null, "proposal-field");
      timeIn.value = isEvent ? (prop.start || "") : (prop.due || "");
      timeIn.placeholder = isEvent ? "YYYY-MM-DDTHH:MM:00" : "Due date (YYYY-MM-DD)";
      const confirmBtn = el("button", isEvent ? "Add to Calendar" : "Add to Calendar Tasks", "btn primary");
      confirmBtn.type = "button";
      confirmBtn.onclick = async () => {
        try {
          const payload = isEvent
            ? { title: titleIn.value, start: timeIn.value, end: prop.end || "", location: prop.location || "", description: prop.description || "" }
            : { title: titleIn.value, due: timeIn.value, notes: prop.notes || "" };
          await call("execute_action", { space: state.space, action: t, payload: JSON.stringify(payload) });
          await refresh();
          notice(isEvent ? "Event scheduled" : "Task added");
        } catch (err) { showError(err); }
      };
      card.append(head, titleIn, timeIn, confirmBtn);
      return card;
    }

    return card;
  }

  function setAiMode(mode) {
    state.aiMode = mode;
    document.querySelectorAll(".mode-chip").forEach((b) => {
      b.classList.toggle("active", b.dataset.mode === mode);
    });
  }

  async function quickAiGenerate(mode, promptText) {
    ensureAiDrawerOpen();
    setAiMode(mode);
    $("prompt").value = promptText;
    await submitPrompt();
  }

  async function submitPrompt() {
    const prompt = $("prompt").value.trim();
    if (!prompt || !state.space) return;
    $("prompt").value = "";
    const selectedIds = Array.from(state.selected).join(",");
    state.messages = [...state.messages, { role: "user", content: prompt }, { role: "assistant", pending: true }];
    renderAiMessages();
    $("send-btn").disabled = true;
    try {
      const res = await call("ask", {
        space: state.space,
        prompt,
        chat: state.chat || undefined,
        items: selectedIds,
        mode: state.aiMode,
      });
      state.chat = res.chat;
      state.messages = (await call("messages", { chat: res.chat })).messages;
      await refresh(true);
      renderAiChatsSelect();
      renderAiMessages();
    } catch (err) {
      state.messages = state.messages.filter((m) => !m.pending);
      renderAiMessages();
      showError(err);
    } finally {
      $("send-btn").disabled = false;
    }
  }

  /* Dialogs: Import, Space, Tags, Export */
  async function openImportDialog(kind) {
    state.importKind = kind || "file";
    document.querySelectorAll("[data-import-kind]").forEach((b) => {
      b.classList.toggle("active", b.dataset.importKind === state.importKind);
    });
    $("import-path-bar").hidden = state.importKind !== "file";
    $("candidate-query").value = "";
    $("import-dialog").showModal();
    await loadCandidates();
  }

  async function loadCandidates() {
    const box = $("candidate-results");
    box.replaceChildren(el("div", "Loading…", "nav-empty"));
    try {
      const res = await call("candidates", {
        kind: state.importKind,
        query: $("candidate-query").value,
        location: $("file-location").value || ".",
      });
      if (res.location) $("file-location").value = res.location;
      box.replaceChildren();
      const items = res.items || [];
      if (!items.length) {
        box.append(el("div", "No items found.", "nav-empty"));
        return;
      }
      items.forEach((cand) => {
        const row = el("div", null, "cand-row");
        const main = el("button", null, "cand-main");
        main.type = "button";
        const sub = state.importKind === "file" ? (cand.subtype || (cand.directory ? "folder" : "file")) : state.importKind;
        const title = cand.name || cand.subject || cand.title || "Untitled";
        const detail = state.importKind === "file"
          ? (cand.directory ? "Folder" : formatSize(cand.size))
          : state.importKind === "mail"
            ? [cand.from, formatRelDate(cand.date)].filter(Boolean).join(" · ")
            : formatRelDate(cand.start);

        const textWrap = el("div", null, "cand-text");
        textWrap.append(el("b", title));
        if (detail) textWrap.append(el("span", detail));
        main.append(typeGlyph(sub, false), textWrap);

        if (state.importKind === "file" && cand.directory) {
          main.onclick = () => { $("file-location").value = cand.ref; loadCandidates(); };
        }

        const addBtn = el("button", cand.directory ? "Share folder" : "Add", "btn subtle");
        addBtn.type = "button";
        addBtn.onclick = async () => {
          const ref = cand.ref || cand.id;
          addBtn.disabled = true;
          try {
            await call("add", {
              space: state.space, kind: state.importKind, ref: String(ref),
              tags: $("new-item-tags").value,
            });
            addBtn.textContent = "Added";
            await refresh();
          } catch (err) {
            addBtn.disabled = false;
            showError(err);
          }
        };
        row.append(main, addBtn);
        box.append(row);
      });
    } catch (err) {
      box.replaceChildren(el("div", err.message || String(err), "nav-empty"));
    }
  }

  function openSpaceDialog(existing) {
    $("space-dialog-title").textContent = existing ? "Rename project" : "New project";
    $("space-edit-id").value = existing?.id || "";
    $("space-name").value = existing?.name || "";
    $("space-dialog").showModal();
    $("space-name").focus();
  }

  function openTagsDialog(entry) {
    $("tags-id").value = entry.id;
    state.tagDraft = [...(entry.tags || [])];
    state.tagDraftColor = "blue";
    $("tags-value").value = "";
    renderTagsDraft();
    $("tags-dialog").showModal();
    $("tags-value").focus();
  }

  function renderTagsDraft() {
    const box = $("tags-pill-editor");
    box.replaceChildren();
    state.tagDraft.forEach((t, idx) => {
      const pill = el("span", null, "tag-pill");
      pill.append(el("span", null, `tag-dot ${tagColor(t)}`), el("span", t));
      const x = el("button", "×", "ghost-chip");
      x.type = "button";
      x.style.height = "16px"; x.style.padding = "0 3px";
      x.onclick = () => { state.tagDraft.splice(idx, 1); renderTagsDraft(); };
      pill.append(x);
      box.append(pill);
    });
    const row = $("tags-color-row");
    row.replaceChildren();
    TAG_COLORS.forEach((c) => {
      const dot = el("button", null, `swatch-dot ${c}${state.tagDraftColor === c ? " selected" : ""}`);
      dot.type = "button";
      dot.onclick = () => { state.tagDraftColor = c; renderTagsDraft(); };
      row.append(dot);
    });
  }

  function openExportDialog(title, body, ext) {
    const slug = String(title || "document").toLowerCase().replace(/[^a-z0-9\u4e00-\u9fa5]+/g, "-").replace(/^-|-$/g, "") || "document";
    $("export-title").value = title || "Document";
    $("export-body").value = body || "";
    $("export-path").value = `~/Documents/${slug}${ext || ".md"}`;
    $("export-dialog").showModal();
  }

  /* Refresh State */
  async function refresh(skipChatReset) {
    const spacesRes = await call("spaces");
    state.spaces = spacesRes.spaces;
    if (spacesRes.initial_space && state.spaces.find((s) => s.id === spacesRes.initial_space)) {
      state.space = spacesRes.initial_space;
    } else if (!state.spaces.find((s) => s.id === state.space)) {
      state.space = state.spaces[0]?.id || "";
    }
    if (!state.space) return;
    state.overview = await call("overview", { space: state.space });
    const openPaths = new Set([...state.expandedFolders, ...state.expandedCardFolders]);
    state.folderEntries.clear();
    await Promise.all(
      Array.from(openPaths).map((p) => ensureFolderLoaded(p, true).catch(() => {}))
    );
    renderSpaceMenu();
    renderFilterControls();
    renderNavigator();
    renderMain();
    renderAiChatsSelect();
    if (!skipChatReset) renderAiMessages();
  }

  /* Resizable Split Stage */
  function bindStageResizer() {
    const handle = $("stage-resizer");
    const stage = $("split-stage");
    handle.addEventListener("pointerdown", (ev) => {
      ev.preventDefault();
      const sx = ev.clientX;
      const sw = stage.getBoundingClientRect().width;
      handle.setPointerCapture(ev.pointerId);
      const onMove = (mev) => {
        const nw = Math.max(340, Math.min(window.innerWidth * 0.68, sw - (mev.clientX - sx)));
        stage.style.width = `${Math.round(nw)}px`;
      };
      const onUp = () => {
        handle.removeEventListener("pointermove", onMove);
        handle.removeEventListener("pointerup", onUp);
      };
      handle.addEventListener("pointermove", onMove);
      handle.addEventListener("pointerup", onUp);
    });
  }

  /* Global Wire-up */
  function bindEvents() {
    document.addEventListener("click", (ev) => {
      if (!ev.target.closest(".pop-wrap, .ctx-menu")) closeAllMenus();
    });

    document.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") {
        closeAllMenus();
        if (!$("presenter").hidden) { $("presenter").hidden = true; return; }
      }
      if (!$("presenter").hidden) {
        if (ev.key === "ArrowRight" || ev.key === " ") { state.presIdx += 1; renderPresenterSlide(); }
        if (ev.key === "ArrowLeft") { state.presIdx -= 1; renderPresenterSlide(); }
        return;
      }
      const inField = ["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement?.tagName);
      if (ev.code === "Space" && !inField) {
        state.spaceHeld = true;
        $("canvas-viewport").classList.add("panning");
      }
      if (!inField && ev.key === "/") {
        ev.preventDefault();
        $("search-input").focus();
      }
      if (!inField && (ev.key === "Delete" || ev.key === "Backspace") && state.selected.size) {
        removeItems(Array.from(state.selected));
      }
    });

    document.addEventListener("keyup", (ev) => {
      if (ev.code === "Space") {
        state.spaceHeld = false;
        if (state.tool !== "pan") $("canvas-viewport").classList.remove("panning");
      }
    });

    $("toggle-nav").onclick = () => $("navigator").classList.toggle("collapsed");
    $("toggle-ai").onclick = () => {
      const closed = $("ai-drawer").classList.toggle("collapsed");
      $("toggle-ai").classList.toggle("active-toggle", !closed);
    };

    $("space-button").onclick = () => toggleMenu("space-menu");
    $("filter-type-btn").onclick = () => toggleMenu("filter-type-menu");
    $("filter-tag-btn").onclick = () => toggleMenu("filter-tag-menu");
    $("filter-time-btn").onclick = () => toggleMenu("filter-time-menu");
    $("sort-btn").onclick = () => toggleMenu("sort-menu");
    $("chat-select-btn").onclick = () => toggleMenu("chat-select-menu");

    document.querySelectorAll("[data-view]").forEach((btn) => {
      btn.onclick = () => {
        state.view = btn.dataset.view;
        document.querySelectorAll("[data-view]").forEach((b) => {
          const on = b.dataset.view === state.view;
          b.classList.toggle("active", on);
          b.setAttribute("aria-selected", String(on));
        });
        renderMain();
      };
    });

    $("search-input").oninput = () => {
      state.query = $("search-input").value.trim().toLowerCase();
      renderFilterControls();
      renderMain();
    };
    $("clear-filters").onclick = () => {
      state.query = ""; $("search-input").value = "";
      state.filterKind = ""; state.filterExt = "";
      state.filterTags.clear();
      state.filterDays = 0;
      renderFilterControls();
      renderNavigator();
      renderMain();
    };

    document.querySelectorAll("#list-viewport thead th[data-sort-col]").forEach((th) => {
      th.onclick = () => {
        const col = th.dataset.sortCol;
        if (state.sortBy === col) state.sortDir *= -1;
        else { state.sortBy = col; state.sortDir = 1; }
        renderFilterControls();
        renderListView();
      };
    });

    $("select-all-rows").onchange = (ev) => {
      if (ev.target.checked) {
        state.selected = new Set(allEntries().filter(matchesFilter).map((e) => e.id));
      } else {
        state.selected.clear();
      }
      reflectSelectionUI();
    };

    // Tool rail
    document.querySelectorAll("[data-tool]").forEach((btn) => {
      btn.onclick = () => {
        state.tool = btn.dataset.tool;
        document.querySelectorAll("[data-tool]").forEach((b) => b.classList.toggle("active", b === btn));
        $("canvas-viewport").classList.toggle("panning", state.tool === "pan");
      };
    });
    $("rail-section").onclick = async () => {
      const vp = $("canvas-viewport").getBoundingClientRect();
      const c = screenToCanvas(vp.left + vp.width / 2, vp.top + vp.height / 2);
      await call("section_save", {
        space: state.space,
        title: `Section ${(state.overview?.sections?.length || 0) + 1}`,
        color: SEC_COLORS[(state.overview?.sections?.length || 0) % SEC_COLORS.length],
        x: snap(c.x - 270), y: snap(c.y - 180), w: 540, h: 360,
      });
      await refresh();
    };
    document.querySelectorAll("[data-create]").forEach((btn) => {
      btn.onclick = () => {
        const k = btn.dataset.create;
        const titles = {
          doc: "Project specification", deck: "Presentation deck",
          sheet: "Project tracker", widget: "Milestone checklist", note: "Quick note",
        };
        createArtifact(k, titles[k] || "Untitled", "", undefined, undefined, k !== "widget");
      };
    });
    $("nav-new-doc").onclick = () => createArtifact("doc", "Untitled document", "", undefined, undefined, true);

    $("tidy-btn").onclick = () => tidyCards(false);
    $("open-import").onclick = () => openImportDialog("file");

    // Selection bar
    $("sel-ask").onclick = () => { ensureAiDrawerOpen(); $("prompt").focus(); };
    $("sel-section").onclick = () => groupSelectionInSection();
    $("sel-tag").onclick = () => {
      const first = findEntry(Array.from(state.selected)[0]);
      if (first) openTagsDialog(first);
    };
    $("sel-tidy").onclick = () => tidyCards(true);
    $("sel-remove").onclick = () => removeItems(Array.from(state.selected));
    $("sel-clear").onclick = () => { state.selected.clear(); reflectSelectionUI(); };

    // Zoom HUD
    $("zoom-in").onclick = () => setZoom(state.zoom * 1.2);
    $("zoom-out").onclick = () => setZoom(state.zoom / 1.2);
    $("zoom-reset").onclick = () => setZoom(1);
    $("zoom-fit").onclick = () => fitCanvas();

    // Split Stage
    $("stage-close-all").onclick = () => { state.openTabs = []; state.activeTab = ""; renderSplitStage(); };
    bindStageResizer();

    // Presenter
    $("pres-prev").onclick = () => { state.presIdx -= 1; renderPresenterSlide(); };
    $("pres-next").onclick = () => { state.presIdx += 1; renderPresenterSlide(); };
    $("pres-exit").onclick = () => { $("presenter").hidden = true; };

    // AI Drawer
    $("new-chat-btn").onclick = () => {
      closeAllMenus();
      state.chat = ""; state.messages = [];
      renderAiChatsSelect(); renderAiMessages();
      $("prompt").focus();
    };
    $("del-chat-btn").onclick = async () => {
      if (!state.chat) return;
      try {
        await call("chat_delete", { id: state.chat });
        state.chat = ""; state.messages = [];
        await refresh();
      } catch (err) { showError(err); }
    };
    document.querySelectorAll(".mode-chip").forEach((chip) => {
      chip.onclick = () => setAiMode(chip.dataset.mode);
    });
    $("composer").onsubmit = (ev) => { ev.preventDefault(); submitPrompt(); };
    $("prompt").onkeydown = (ev) => {
      if (ev.key === "Enter" && !ev.shiftKey) { ev.preventDefault(); submitPrompt(); }
    };

    // Import dialog
    $("close-import").onclick = () => $("import-dialog").close();
    document.querySelectorAll("[data-import-kind]").forEach((btn) => {
      btn.onclick = () => {
        state.importKind = btn.dataset.importKind;
        document.querySelectorAll("[data-import-kind]").forEach((b) => b.classList.toggle("active", b === btn));
        $("import-path-bar").hidden = state.importKind !== "file";
        loadCandidates();
      };
    });
    $("browse-files").onclick = loadCandidates;
    $("import-up").onclick = () => {
      const cur = $("file-location").value.replace(/\/+$/, "");
      const parent = cur.includes("/") ? (cur.slice(0, cur.lastIndexOf("/")) || "/") : ".";
      $("file-location").value = parent;
      loadCandidates();
    };
    $("candidate-query").oninput = () => loadCandidates();

    // Space dialog
    $("close-space").onclick = () => $("space-dialog").close();
    $("cancel-space").onclick = () => $("space-dialog").close();
    $("space-form").onsubmit = async (ev) => {
      ev.preventDefault();
      try {
        const editId = $("space-edit-id").value || undefined;
        const saved = await call("space_save", { name: $("space-name").value, id: editId });
        $("space-dialog").close();
        state.space = saved.id;
        await refresh();
      } catch (err) { showError(err); }
    };

    // Tags dialog
    $("close-tags").onclick = () => $("tags-dialog").close();
    $("cancel-tags").onclick = () => $("tags-dialog").close();
    $("tags-value").onkeydown = (ev) => {
      if (ev.key === "Enter" || ev.key === ",") {
        ev.preventDefault();
        const val = $("tags-value").value.replace(/,/g, "").trim();
        if (val && !state.tagDraft.includes(val)) state.tagDraft.push(val);
        $("tags-value").value = "";
        renderTagsDraft();
      }
    };
    $("tags-form").onsubmit = async (ev) => {
      ev.preventDefault();
      const pending = $("tags-value").value.trim();
      if (pending && !state.tagDraft.includes(pending)) state.tagDraft.push(pending);
      const targets = state.selected.size > 1 ? Array.from(state.selected) : [$("tags-id").value];
      try {
        for (const id of targets) {
          await call("tag", {
            space: state.space, id,
            tags: state.tagDraft.join(", "),
            color: state.tagDraftColor,
          });
        }
        $("tags-dialog").close();
        await refresh();
      } catch (err) { showError(err); }
    };

    // Export dialog
    $("close-export").onclick = () => $("export-dialog").close();
    $("cancel-export").onclick = () => $("export-dialog").close();
    $("export-form").onsubmit = async (ev) => {
      ev.preventDefault();
      try {
        const res = await call("save_document", {
          space: state.space,
          title: $("export-title").value,
          body: $("export-body").value,
          path: $("export-path").value,
        });
        $("export-dialog").close();
        await refresh();
        notice(`Saved ${res.path}`);
      } catch (err) { showError(err); }
    };

    bindCanvasViewportEvents();

    let lastFocusRefresh = 0;
    const syncOnFocus = () => {
      if (!state.app || document.hidden) return;
      if (document.querySelector("dialog[open]")) return;
      const now = Date.now();
      if (now - lastFocusRefresh < 800) return;
      lastFocusRefresh = now;
      refresh(true).catch(() => {});
    };
    window.addEventListener("focus", syncOnFocus);
    document.addEventListener("visibilitychange", syncOnFocus);
  }

  bindEvents();
  if (window.innerWidth < 1180) {
    $("ai-drawer").classList.add("collapsed");
    $("toggle-ai").classList.remove("active-toggle");
  }
  if (window.innerWidth < 820) {
    $("navigator").classList.add("collapsed");
  }
  YuOsApp.ready.then(async (app) => {
    state.app = app;
    try {
      await refresh();
      requestAnimationFrame(() => fitCanvas());
    } catch (err) { showError(err); }
  }).catch(showError);
}());
