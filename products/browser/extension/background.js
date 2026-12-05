// Yu OS Agent — background service worker.
//
// Connects a long-lived Native Messaging port to com.yuos.browser, then
// translates requests coming from the host into chrome.tabs / chrome.scripting
// calls and forwards results back.  The port stays open for the lifetime of
// the SW, which keeps the SW awake (an active native port is treated as
// "in use" by Chromium, so the 30 s idle timeout does not kill us).
//
// Wire format (both directions on the port):
//   { id: "<uuid>", verb: "<verb>", args: {...} }
//   { id: "<uuid>", ok: true,  result: {...} }
//   { id: "<uuid>", ok: false, error: "..." }

const HOST_NAME = "com.yuos.browser";
const PASSWORDS_HOST = "com.yuos.passwords";
const PENDING_SAVE_TTL_MS = 30_000;
const RECONNECT_BACKOFF_MS = [500, 1000, 2000, 5000, 10000];
// A connection is considered "stable" — and the backoff index reset — only
// after STABLE_MS without a disconnect, OR after at least one successful
// message round-trip. This stops a retry storm when the host accepts the
// connectNative handshake but then immediately drops us.
const STABLE_MS = 5000;
// Defense-in-depth limits for the `eval` verb (see HANDLERS["eval"]).
const EVAL_MAX_BYTES = 64 * 1024;
const EVAL_FORBIDDEN = /\bimport\s*\(|\bchrome\.|\bbrowser\.|__proto__/;

let port = null;
let reconnectIdx = 0;
let stableTimer = null;
let seenRoundTrip = false;
let paused = true;
let browserStateGeneration = 0;

chrome.tabs.onActivated.addListener(() => {
  browserStateGeneration++;
});
chrome.tabs.onUpdated.addListener((_tabId, changeInfo) => {
  if (changeInfo.url !== undefined || changeInfo.status === "loading") {
    browserStateGeneration++;
  }
});
chrome.tabs.onRemoved.addListener((tabId) => {
  browserStateGeneration++;
  chrome.storage.session.remove(`pwPending:${tabId}`).catch(() => {});
});
chrome.tabs.onReplaced.addListener(() => {
  browserStateGeneration++;
});

function setState(s) {
  const badge = { idle: "", acting: "•", paused: "-", error: "!" }[s] ?? "";
  const colour = {
    idle: "#666",
    acting: "#10b981",
    paused: "#666",
    error: "#ef4444",
  }[s] ?? "#666";
  try {
    chrome.action.setBadgeBackgroundColor({ color: colour });
    chrome.action.setBadgeText({ text: badge });
  } catch (_) {}
}

function connect() {
  if (paused || port) return;
  let connection;
  try {
    connection = chrome.runtime.connectNative(HOST_NAME);
    port = connection;
  } catch (e) {
    console.warn("[yuos-agent] connectNative threw:", e);
    scheduleReconnect();
    return;
  }
  // Do NOT reset reconnectIdx here — the host may disconnect immediately
  // after the handshake, which would otherwise cause a 500 ms retry storm.
  // Reset only after a stable interval or a successful round-trip.
  seenRoundTrip = false;
  if (stableTimer) clearTimeout(stableTimer);
  stableTimer = setTimeout(() => {
    if (port) reconnectIdx = 0;
    stableTimer = null;
  }, STABLE_MS);
  connection.onMessage.addListener((message) => onHostMessage(connection, message));
  connection.onDisconnect.addListener(() => {
    const err = chrome.runtime.lastError;
    if (port !== connection) return;
    console.warn("[yuos-agent] host disconnected:", err && err.message);
    port = null;
    if (stableTimer) { clearTimeout(stableTimer); stableTimer = null; }
    setState("error");
    scheduleReconnect();
  });
  setState("idle");
}

function scheduleReconnect() {
  const delay = RECONNECT_BACKOFF_MS[
    Math.min(reconnectIdx, RECONNECT_BACKOFF_MS.length - 1)
  ];
  reconnectIdx++;
  setTimeout(connect, delay);
}

async function onHostMessage(connection, msg) {
  if (port !== connection) return;
  const id = msg && msg.id;
  const verb = msg && msg.verb;
  const args = (msg && msg.args) || {};
  if (!id || !verb) {
    reply(connection, id || "no-id", false, null, "request missing id or verb");
    return;
  }
  setState("acting");
  try {
    const handler = HANDLERS[verb];
    if (!handler) throw new Error(`unknown verb: ${verb}`);
    const result = await handler(args);
    reply(connection, id, true, result, null);
  } catch (e) {
    reply(connection, id, false, null, e && e.message ? e.message : String(e));
  } finally {
    if (port === connection) setState("idle");
    // First successful (or even handled-with-error) round-trip from the
    // host means the channel is functioning. Reset reconnect backoff so
    // the *next* disconnect starts from the shortest delay again.
    if (port === connection && !seenRoundTrip) {
      seenRoundTrip = true;
      reconnectIdx = 0;
    }
  }
}

function reply(connection, id, ok, result, error) {
  if (port !== connection) return;
  const msg = { id, ok };
  if (ok) msg.result = result;
  else msg.error = error || "unknown error";
  try {
    connection.postMessage(msg);
  } catch (e) {
    console.warn("[yuos-agent] postMessage failed:", e);
  }
}

function originScope(rawUrl) {
  const parsed = new URL(rawUrl);
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    throw new Error("tab is not on an HTTP or HTTPS origin");
  }
  const port = parsed.port || (parsed.protocol === "https:" ? "443" : "80");
  return `${parsed.protocol}//${parsed.hostname}:${port}`;
}

async function requireExpectedOrigin(tabId, expectedOrigin) {
  if (typeof expectedOrigin !== "string" || expectedOrigin.length === 0) {
    throw new Error("expected_origin is required");
  }
  const tab = await chrome.tabs.get(tabId);
  if (originScope(tab.url || "") !== expectedOrigin) {
    throw new Error("tab origin changed before the authorized browser action");
  }
  return tab;
}

async function requireActiveExpectedOrigin(windowId, tabId, expectedOrigin) {
  const [active] = await chrome.tabs.query({ active: true, windowId });
  if (!active || active.id !== tabId) {
    throw new Error("target tab is no longer active for capture");
  }
  if (originScope(active.url || "") !== expectedOrigin) {
    throw new Error("active tab origin changed during capture");
  }
}

function verifyNavigation(tab, destination) {
  return new Promise((resolve) => {
    const finish = (verified) => {
      chrome.tabs.onUpdated.removeListener(onUpdated);
      clearTimeout(timeout);
      resolve({ verified });
    };
    const check = (current) => {
      if (!current.active || current.windowId !== tab.windowId
        || (current.url !== tab.url && current.url !== destination)) {
        finish(false);
      } else if (current.url === destination && current.status === "complete") {
        finish(true);
      }
    };
    const onUpdated = (id, _changes, current) => {
      if (id === tab.id) check(current);
    };
    const timeout = setTimeout(() => finish(false), 2000);
    chrome.tabs.onUpdated.addListener(onUpdated);
    chrome.tabs.get(tab.id).then(check, () => finish(false));
  });
}

// ---------------------------------------------------------------------------
// Verb handlers
// ---------------------------------------------------------------------------

const HANDLERS = {
  "tabs.list": async () => {
    const tabs = await chrome.tabs.query({});
    const filtered = tabs.filter((t) => !t.incognito);
    return {
      tabs: filtered.map((t) => ({
        id: t.id,
        windowId: t.windowId,
        title: t.title || "",
        url: t.url || "",
        active: !!t.active,
        audible: !!t.audible,
        pinned: !!t.pinned,
        incognito: !!t.incognito,
      })),
    };
  },

  "tabs.activate": async ({ id }) => {
    const tab = await chrome.tabs.get(id);
    await chrome.windows.update(tab.windowId, { focused: true });
    await chrome.tabs.update(id, { active: true });
    return { activated: id };
  },

  "nav.go": async ({ id, url }) => {
    await chrome.tabs.update(id, { url });
    return { navigated: id, url };
  },

  "nav.follow": async ({ id, ref, expected_origin }) => {
    const tab = await requireExpectedOrigin(id, expected_origin);
    if (!tab.active) throw new Error("target tab is no longer active");
    const { destination } = await sendToContent(id, {
      kind: "followLink", ref, expected_origin,
    });
    return verifyNavigation(tab, destination);
  },

  "dom.query": async ({ id, selector, expected_origin }) => {
    await requireExpectedOrigin(id, expected_origin);
    return sendToContent(id, {
      kind: "query",
      selector,
      expected_origin,
    });
  },

  "dom.click": async ({ id, ref, expected_origin }) => {
    await requireExpectedOrigin(id, expected_origin);
    return sendToContent(id, { kind: "click", ref, expected_origin });
  },

  "dom.fill": async ({ id, ref, value, allow_secret, expected_origin }) => {
    await requireExpectedOrigin(id, expected_origin);
    return sendToContent(id, {
      kind: "fill",
      ref,
      value,
      allow_secret: !!allow_secret,
      expected_origin,
    });
  },

  "page.snapshot": async ({ id, kind, expected_origin }) => {
    const tab = await requireExpectedOrigin(id, expected_origin);
    if (kind === "links" && !tab.active) throw new Error("target tab is no longer active");
    return sendToContent(id, {
      kind: "snapshot",
      snapshot_kind: kind || "ax",
      expected_origin,
    });
  },

  "page.screenshot": async ({ id, expected_origin }) => {
    const tab = await requireExpectedOrigin(id, expected_origin);
    await chrome.windows.update(tab.windowId, { focused: true });
    await chrome.tabs.update(id, { active: true });
    await sleep(150);
    await requireActiveExpectedOrigin(tab.windowId, id, expected_origin);
    const captureGeneration = browserStateGeneration;
    const dataUrl = await chrome.tabs.captureVisibleTab(tab.windowId, {
      format: "png",
    });
    if (browserStateGeneration !== captureGeneration) {
      throw new Error("browser state changed during capture");
    }
    await requireActiveExpectedOrigin(tab.windowId, id, expected_origin);
    const prefix = "data:image/png;base64,";
    if (!dataUrl.startsWith(prefix)) {
      throw new Error("browser capture did not return PNG data");
    }
    const b64 = dataUrl.slice(prefix.length);
    return { data: b64 };
  },

  "eval": async ({ id, expr, allow_eval, expected_origin }) => {
    await requireExpectedOrigin(id, expected_origin);
    // Defense in depth: even if the host is trusted, refuse to evaluate
    // arbitrary JS unless the caller explicitly opts in *and* the code
    // passes a few sanity filters. The actual evaluation still runs in
    // the page's MAIN world via chrome.scripting.executeScript, which
    // is already process-isolated from the extension.
    if (!allow_eval) {
      throw new Error(
        "eval requires { allow_eval: true } cap — the caller must " +
        "explicitly opt in (see browser-agent --allow-eval policy)."
      );
    }
    if (typeof expr !== "string") {
      throw new Error("eval: expr must be a string");
    }
    // UTF-8 byte length (not character count) so the limit is meaningful.
    const byteLen = new TextEncoder().encode(expr).length;
    if (byteLen > EVAL_MAX_BYTES) {
      throw new Error(
        `eval: expr too large (${byteLen} bytes > ${EVAL_MAX_BYTES})`
      );
    }
    if (EVAL_FORBIDDEN.test(expr)) {
      throw new Error(
        "eval: expr contains forbidden token (import(, chrome., browser., __proto__)"
      );
    }
    const [{ result }] = await chrome.scripting.executeScript({
      target: { tabId: id },
      world: "MAIN",
      func: (code, expectedOrigin) => {
        const protocol = window.location.protocol;
        const hostname = window.location.hostname;
        const port =
          window.location.port || (protocol === "https:" ? "443" : "80");
        if (
          (protocol !== "http:" && protocol !== "https:") ||
          `${protocol}//${hostname}:${port}` !== expectedOrigin
        ) {
          throw new Error(
            "page origin changed before the authorized eval action"
          );
        }
        try {
          // eslint-disable-next-line no-new-func
          const v = new Function(`return (${code})`)();
          return { ok: true, value: serialise(v) };
        } catch (e) {
          return { ok: false, error: String(e && e.message ? e.message : e) };
        }
        function serialise(v) {
          if (v === null || v === undefined) return v;
          const t = typeof v;
          if (t === "string" || t === "number" || t === "boolean") return v;
          try { return JSON.parse(JSON.stringify(v)); } catch (_) { return String(v); }
        }
      },
      args: [expr, expected_origin],
    });
    if (!result || result.ok !== true) {
      throw new Error("eval execution failed");
    }
    return result;
  },
};

async function sendToContent(tabId, message) {
  try {
    const response = await chrome.tabs.sendMessage(
      tabId,
      {
        yuos_agent: true,
        ...message,
      },
      { frameId: 0 }
    );
    if (response && response.error) throw new Error(response.error);
    return response && response.result !== undefined ? response.result : response;
  } catch (e) {
    if (
      e &&
      typeof e.message === "string" &&
      e.message.includes("Could not establish connection")
    ) {
      throw new Error(
        "content script not ready in tab (page is restricted or still loading)"
      );
    }
    throw e;
  }
}

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

// ---------------------------------------------------------------------------
// Side panel & internal Browser AI controls
// ---------------------------------------------------------------------------

function configureSidePanel() {
  void chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true }).catch((error) => {
    console.warn("[yuos-agent] cannot configure the side panel:", error);
  });
}

function closeRestoredSidePanel() {
  void chrome.sidePanel.setOptions({ enabled: false })
    .then(() => chrome.sidePanel.setOptions({ enabled: true }))
    .catch((error) => {
      console.warn("[yuos-agent] cannot close the restored side panel:", error);
    });
}

configureSidePanel();
chrome.runtime.onInstalled.addListener(configureSidePanel);
chrome.runtime.onStartup.addListener(configureSidePanel);
chrome.runtime.onStartup.addListener(closeRestoredSidePanel);

async function waitForLoad(tabId, timeoutMs = 15000) {
  await sleep(300);
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const tab = await chrome.tabs.get(tabId).catch(() => null);
    if (!tab || tab.status === "complete") break;
    await sleep(250);
  }
  await sleep(300);
}

async function tabContext(tab, withElements) {
  const context = { id: tab.id, title: tab.title || "", url: tab.url || "" };
  let expected;
  try {
    expected = originScope(tab.url);
  } catch (_) {
    return context;
  }
  try {
    const snap = await sendToContent(tab.id, { kind: "snapshot", snapshot_kind: "text", expected_origin: expected });
    context.text = (snap.text || "").slice(0, withElements ? 10000 : 6000);
    if (snap.selection) context.selection = snap.selection;
  } catch (_) {}
  if (!withElements) return context;
  try {
    const query = await sendToContent(tab.id, {
      kind: "query",
      selector: "a[href], button, input, textarea, select, [role='button'], [role='link']",
      expected_origin: expected,
    });
    context.elements = (query.matches || [])
      .filter((el) => el.visible && !el.secret)
      .slice(0, 80)
      .map((el) => ({ ref: el.ref, tag: el.tag, text: el.text, attrs: el.attrs }));
  } catch (_) {}
  return context;
}

async function handleInternalBrowserAction(action, args = {}) {
  const windowId = args.windowId;
  const activeTab = Number.isInteger(Number(args.tab_id)) && args.tab_id !== undefined
    ? await chrome.tabs.get(Number(args.tab_id)).catch(() => null)
    : (await chrome.tabs.query(
      windowId !== undefined ? { active: true, windowId } : { active: true, currentWindow: true }
    ))[0];
  if (activeTab && windowId !== undefined && activeTab.windowId !== windowId) {
    throw new Error("tab is outside the current browser window");
  }

  if (action === "get_context") {
    const targetWindowId = activeTab?.windowId ?? windowId;
    const allTabs = (await chrome.tabs.query(targetWindowId !== undefined ? { windowId: targetWindowId } : {}))
      .filter((t) => !t.incognito)
      .map((t) => ({
        id: t.id, title: t.title || "", url: t.url || "", active: !!t.active,
        favicon: t.favIconUrl || "", groupId: t.groupId,
      }));
    const groups = await chrome.tabGroups.query(targetWindowId !== undefined ? { windowId: targetWindowId } : {});
    if (!activeTab?.id || !activeTab.url || activeTab.incognito) {
      return { active_tab: null, tabs: allTabs, groups };
    }
    return {
      active_tab: { ...(await tabContext(activeTab, true)), groupId: activeTab.groupId },
      tabs: allTabs,
      groups,
    };
  }

  if (action === "read_tab") {
    const target = await chrome.tabs.get(Number(args.tab_id));
    if (target.incognito) throw new Error("private tabs are not readable");
    return tabContext(target, false);
  }

  if (action === "group_tabs") {
    const tabIds = [...new Set((args.tab_ids || []).map(Number).filter(Number.isInteger))];
    if (!tabIds.length) throw new Error("at least one tab_id is required");
    const targetTabs = await Promise.all(tabIds.map((id) => chrome.tabs.get(id)));
    if (targetTabs.some((tab) => tab.incognito || (windowId !== undefined && tab.windowId !== windowId))) {
      throw new Error("tabs must be in the current non-private window");
    }
    const groupId = await chrome.tabs.group({ tabIds });
    const title = String(args.title || "").trim();
    const update = {};
    if (title) update.title = title.slice(0, 100);
    if (["grey", "blue", "red", "yellow", "green", "pink", "purple", "cyan", "orange"].includes(args.color)) {
      update.color = args.color;
    }
    if (Object.keys(update).length) await chrome.tabGroups.update(groupId, update);
    return { group_id: groupId, tab_ids: tabIds, title: title || "" };
  }

  if (action === "ungroup_tabs") {
    const tabIds = [...new Set((args.tab_ids || []).map(Number).filter(Number.isInteger))];
    if (!tabIds.length) throw new Error("at least one tab_id is required");
    const targetTabs = await Promise.all(tabIds.map((id) => chrome.tabs.get(id)));
    if (targetTabs.some((tab) => tab.incognito || (windowId !== undefined && tab.windowId !== windowId))) {
      throw new Error("tabs must be in the current non-private window");
    }
    await chrome.tabs.ungroup(tabIds);
    return { tab_ids: tabIds, ungrouped: true };
  }

  if (action === "navigate_tab") {
    let url = String(args.url || "").trim();
    if (!url) throw new Error("url is required");
    if (!/^https?:\/\//i.test(url)) url = `https://${url}`;
    const targetId = activeTab?.id;
    if (!targetId) {
      const created = await chrome.tabs.create({ url, active: true });
      await waitForLoad(created.id);
      return { navigated: created.id, url };
    }
    await chrome.tabs.update(targetId, { url });
    await waitForLoad(targetId);
    return { navigated: targetId, url };
  }

  if (action === "open_tab") {
    let url = String(args.url || "").trim();
    if (!url) throw new Error("url is required");
    if (!/^https?:\/\//i.test(url)) url = `https://${url}`;
    const created = await chrome.tabs.create({ url, active: true, windowId });
    if (Number.isInteger(args.group_id)) await chrome.tabs.group({ tabIds: [created.id], groupId: args.group_id });
    await waitForLoad(created.id);
    return { opened_tab_id: created.id, url };
  }

  if (action === "switch_tab") {
    const tabId = Number(args.tab_id);
    const target = await chrome.tabs.get(tabId);
    await chrome.windows.update(target.windowId, { focused: true });
    await chrome.tabs.update(tabId, { active: true });
    return { switched_to: tabId, title: target.title || "", url: target.url || "" };
  }

  if (action === "close_tab") {
    const tabId = Number(args.tab_id);
    await chrome.tabs.remove(tabId);
    return { closed_tab_id: tabId };
  }

  if (action === "wait") {
    await sleep(Math.min(Math.max(Number(args.seconds) || 1, 0), 10) * 1000);
    return { waited: true };
  }

  if (!activeTab?.id || !activeTab.url) {
    throw new Error("no active web page tab");
  }

  if (action === "go_back") {
    await chrome.tabs.goBack(activeTab.id);
    await waitForLoad(activeTab.id);
    return { went_back: true };
  }
  const expected = originScope(activeTab.url);

  if (action === "click_element") {
    const res = await sendToContent(activeTab.id, {
      kind: "smartClick",
      target: args.target,
      expected_origin: expected,
    });
    await waitForLoad(activeTab.id);
    return res;
  }

  if (action === "press_key") {
    const res = await sendToContent(activeTab.id, {
      kind: "pressKey",
      key: args.key,
      target: args.target,
      expected_origin: expected,
    });
    await waitForLoad(activeTab.id);
    return res;
  }

  if (action === "select_option") {
    return sendToContent(activeTab.id, {
      kind: "selectOption",
      target: args.target,
      option: args.option,
      expected_origin: expected,
    });
  }

  if (action === "fill_input") {
    return sendToContent(activeTab.id, {
      kind: "smartFill",
      target: args.target,
      value: args.value,
      expected_origin: expected,
    });
  }

  if (action === "scroll_page") {
    return sendToContent(activeTab.id, {
      kind: "scroll",
      direction: args.direction || "down",
      expected_origin: expected,
    });
  }

  if (action === "read_page") {
    return handleInternalBrowserAction("get_context", { windowId, tab_id: args.tab_id });
  }

  throw new Error(`unknown browser action: ${action}`);
}

function canonicalOrigin(rawUrl) {
  const parsed = new URL(rawUrl);
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    throw new Error("tab is not on an HTTP or HTTPS origin");
  }
  const host = parsed.hostname.toLowerCase();
  const defaultPort = parsed.protocol === "https:" ? "443" : "80";
  const port = parsed.port && parsed.port !== defaultPort ? `:${parsed.port}` : "";
  return { origin: `${parsed.protocol}//${host}${port}`, host };
}

function callPasswordsHost(payload) {
  return new Promise((resolve, reject) => {
    chrome.runtime.sendNativeMessage(PASSWORDS_HOST, payload, (response) => {
      const err = chrome.runtime.lastError;
      if (err) {
        reject(new Error(err.message || "password host unavailable"));
        return;
      }
      if (!response || response.ok !== true) {
        reject(new Error((response && response.error) || "password host error"));
        return;
      }
      resolve(response.result);
    });
  });
}

async function handlePasswordMessage(msg, sender) {
  if (sender.frameId !== 0 || !sender.tab || sender.tab.id === undefined || sender.tab.incognito) {
    throw new Error("password autofill requires a non-incognito top frame");
  }
  const { origin, host } = canonicalOrigin(sender.tab.url || "");
  const pendingKey = `pwPending:${sender.tab.id}`;

  switch (msg.yuos_passwords) {
    case "match": {
      return callPasswordsHost({ action: "match", origin });
    }
    case "fill": {
      if (typeof msg.name !== "string" || !msg.name) {
        throw new Error("missing credential name");
      }
      return callPasswordsHost({ action: "fill", origin, name: msg.name });
    }
    case "stage_save": {
      const username = typeof msg.username === "string" ? msg.username.trim() : "";
      const password = typeof msg.password === "string" ? msg.password : "";
      const title = typeof msg.title === "string" ? msg.title.trim().slice(0, 120) : host;
      if (!password) return { prompt: false };
      const check = await callPasswordsHost({
        action: "check_unchanged",
        origin,
        username,
        password,
      });
      if (check?.unchanged) {
        await chrome.storage.session.remove(pendingKey).catch(() => {});
        return { prompt: false };
      }
      const entry = {
        origin,
        host,
        username,
        password,
        title: title || host,
        exists: Boolean(check?.exists),
        expiresAt: Date.now() + PENDING_SAVE_TTL_MS,
      };
      await chrome.storage.session.set({ [pendingKey]: entry });
      return {
        prompt: true,
        origin: entry.origin,
        host: entry.host,
        username: entry.username,
        title: entry.title,
        exists: entry.exists,
      };
    }
    case "get_pending": {
      const stored = await chrome.storage.session.get(pendingKey);
      const entry = stored[pendingKey];
      if (!entry || Date.now() > entry.expiresAt) {
        if (entry) await chrome.storage.session.remove(pendingKey).catch(() => {});
        return { pending: null };
      }
      return {
        pending: {
          origin: entry.origin,
          host: entry.host,
          username: entry.username,
          title: entry.title,
          exists: Boolean(entry.exists),
        },
      };
    }
    case "commit_pending": {
      const stored = await chrome.storage.session.get(pendingKey);
      const entry = stored[pendingKey];
      if (!entry || Date.now() > entry.expiresAt) {
        await chrome.storage.session.remove(pendingKey).catch(() => {});
        throw new Error("no pending password to save");
      }
      const username =
        typeof msg.username === "string" ? msg.username.trim() : entry.username;
      const saved = await callPasswordsHost({
        action: "save",
        origin: entry.origin,
        username,
        password: entry.password,
        title: entry.title,
      });
      await chrome.storage.session.remove(pendingKey).catch(() => {});
      return saved;
    }
    case "dismiss_pending": {
      await chrome.storage.session.remove(pendingKey).catch(() => {});
      return { dismissed: true };
    }
    default:
      throw new Error(`unknown password action: ${msg.yuos_passwords}`);
  }
}

chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (msg?.yuos_passwords) {
    handlePasswordMessage(msg, sender)
      .then((result) => sendResponse({ ok: true, result }))
      .catch((err) => sendResponse({ ok: false, error: err?.message || String(err) }));
    return true;
  }
  if (sender.url !== chrome.runtime.getURL("popup.html")) return false;
  if (msg?.browserAction) {
    handleInternalBrowserAction(msg.browserAction, msg.args || {})
      .then((result) => sendResponse({ ok: true, result }))
      .catch((err) => sendResponse({ ok: false, error: err?.message || String(err) }));
    return true;
  }
  if (msg?.browserAccess !== "pause" && msg?.browserAccess !== "resume") {
    return false;
  }
  accessReady.then(async () => {
    await chrome.storage.session.set({ browserAccessPaused: msg.browserAccess === "pause" });
    sendResponse({ paused: msg.browserAccess === "pause" });
  }).catch(() => sendResponse({ paused, error: true }));
  return true;
});

function setBrowserAccess(value) {
  paused = value;
  if (paused) {
    const connection = port;
    port = null;
    connection?.disconnect();
    clearTimeout(stableTimer);
    stableTimer = null;
    setState("paused");
  } else {
    reconnectIdx = 0;
    connect();
  }
}

const accessReady = chrome.storage.session.get("browserAccessPaused").then((stored) => {
  setBrowserAccess(Boolean(stored.browserAccessPaused));
});

function wakeBridge() {
  void accessReady.then(connect, () => {});
}

chrome.runtime.onStartup.addListener(wakeBridge);
chrome.runtime.onInstalled.addListener(wakeBridge);

chrome.storage.onChanged.addListener((changes, area) => {
  if (area === "session" && changes.browserAccessPaused) {
    setBrowserAccess(Boolean(changes.browserAccessPaused.newValue));
  }
});
chrome.windows.onRemoved.addListener((id) => {
  chrome.storage.session.remove(`browserChat:${id}`).catch(() => {});
});

void accessReady.catch((error) => {
  setState("error");
  console.warn("[yuos-agent] could not read browser access state:", error);
});
