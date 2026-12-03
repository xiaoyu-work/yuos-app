// Yu OS Agent — content script.
//
// Injected into every frame of every page (per manifest).  Owns a per-page
// element table so background.js can refer to specific elements by handle
// across multiple verbs without re-querying.

(() => {
  if (window !== window.top) return;
  if (window.__yuosAgentInstalled) return;
  window.__yuosAgentInstalled = true;

  const refNonce = new Uint8Array(16);
  crypto.getRandomValues(refNonce);
  const REF_PREFIX =
    "doc#" + Array.from(refNonce, (byte) => byte.toString(16).padStart(2, "0")).join("") + ":el#";
  const LINK_REF_PREFIX = REF_PREFIX.replace(":el#", ":link#");
  const MAX_LINKS = 16;
  const LINK_REF_TTL_MS = 5000;
  // axTree caps — protect callers from pathological pages.
  const AX_MAX_NODES = 10_000;
  const AX_MAX_BYTES = 5 * 1024 * 1024;
  // Periodic prune of dead WeakRefs so long-lived tabs don't leak the
  // `table` Map unbounded.
  const PRUNE_INTERVAL_MS = 30_000;
  let nextRef = 1;
  const table = new Map(); // refId -> WeakRef<Element>
  const observedLinks = new Map();

  function originScope() {
    const parsed = new URL(window.location.href);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      throw new Error("page is not on an HTTP or HTTPS origin");
    }
    const port = parsed.port || (parsed.protocol === "https:" ? "443" : "80");
    return `${parsed.protocol}//${parsed.hostname}:${port}`;
  }

  function requireExpectedOrigin(expectedOrigin) {
    if (
      typeof expectedOrigin !== "string" ||
      expectedOrigin.length === 0 ||
      originScope() !== expectedOrigin
    ) {
      throw new Error("page origin changed before the authorized browser action");
    }
  }

  function makeRef(el) {
    const id = REF_PREFIX + nextRef++;
    table.set(id, new WeakRef(el));
    return id;
  }

  function resolveRef(ref) {
    const wr = table.get(ref);
    if (!wr) return null;
    const el = wr.deref();
    if (!el) {
      table.delete(ref);
      return null;
    }
    if (!el.isConnected) return null;
    return el;
  }

  function pruneRefs() {
    for (const [id, wr] of table) {
      if (wr.deref() === undefined) table.delete(id);
    }
  }
  setInterval(pruneRefs, PRUNE_INTERVAL_MS);

  const SECRET_HINT =
    /\b(?:password|passwd|pwd|secret|token|api key|access key|private key|auth code|authentication code|one time|otp|pin|cvv|cvc|security code|ssn|social security|credit card|card number)\b/;
  const BUTTON_INPUT_TYPES = new Set(["button", "submit", "reset", "image"]);
  const NON_TEXT_INPUT_TYPES = new Set([
    ...BUTTON_INPUT_TYPES,
    "checkbox",
    "radio",
  ]);
  const TEXT_BLOCK_TAGS = new Set([
    "address", "article", "aside", "blockquote", "div", "dl", "fieldset",
    "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4",
    "h5", "h6", "header", "hr", "li", "main", "nav", "ol", "p", "pre",
    "section", "table", "tbody", "td", "tfoot", "th", "thead", "tr", "ul",
  ]);

  function normaliseHint(value) {
    return String(value || "")
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, " ")
      .trim();
  }

  function isSecretField(el) {
    if (!(el instanceof Element)) return false;
    const tag = (el.tagName || "").toLowerCase();
    const type = tag === "input"
      ? (el.getAttribute("type") || "text").toLowerCase()
      : "";
    if (type === "password" || type === "hidden") return true;

    const autocomplete = (el.getAttribute("autocomplete") || "")
      .toLowerCase()
      .split(/\s+/)
      .filter(Boolean);
    if (autocomplete.some((value) =>
      value === "current-password" ||
      value === "new-password" ||
      value === "one-time-code" ||
      value === "webauthn" ||
      value.startsWith("cc-")
    )) {
      return true;
    }
    if (
      el.hasAttribute("data-private") ||
      el.hasAttribute("data-sensitive") ||
      el.hasAttribute("data-secret")
    ) {
      return true;
    }

    const role = (el.getAttribute("role") || "").toLowerCase();
    const fieldLike =
      ["input", "textarea", "select"].includes(tag) ||
      el.isContentEditable ||
      ["textbox", "searchbox", "combobox", "spinbutton"].includes(role);
    if (!fieldLike) return false;

    const hint = normaliseHint([
      el.id,
      el.getAttribute("name"),
      el.getAttribute("aria-label"),
      el.getAttribute("placeholder"),
      el.getAttribute("data-testid"),
    ].filter(Boolean).join(" "));
    return SECRET_HINT.test(hint);
  }

  function isEditableValueElement(el) {
    if (!(el instanceof Element)) return false;
    if (el instanceof HTMLInputElement) {
      const type = (el.type || "text").toLowerCase();
      return !NON_TEXT_INPUT_TYPES.has(type);
    }
    return (
      el instanceof HTMLTextAreaElement ||
      el instanceof HTMLSelectElement ||
      el.isContentEditable
    );
  }

  function hasEditableValue(el) {
    if (!isEditableValueElement(el)) return false;
    if (el.isContentEditable) {
      return !!(el.innerText || el.textContent || "").trim();
    }
    if (el instanceof HTMLSelectElement) {
      return el.selectedIndex >= 0;
    }
    return !!String(el.value || "").trim();
  }

  function redactCurrentValueEcho(el, text) {
    let result = String(text || "");
    if (!result || !isEditableValueElement(el)) return result;

    const values = [];
    if (el.isContentEditable) {
      values.push((el.innerText || el.textContent || "").trim());
    } else if (el instanceof HTMLSelectElement) {
      values.push(String(el.value || "").trim());
      const option = el.selectedOptions && el.selectedOptions[0];
      if (option) values.push((option.textContent || "").trim());
    } else {
      values.push(String(el.value || "").trim());
    }
    for (const value of values.filter(Boolean)) {
      if (result.trim() === value) return "[redacted input]";
      if (value.length >= 3) {
        result = result.split(value).join("[redacted input]");
      }
    }
    return result;
  }

  function explicitAccessibleName(el) {
    const direct =
      el.getAttribute("aria-label") ||
      el.getAttribute("alt") ||
      el.getAttribute("title") ||
      el.getAttribute("placeholder") ||
      "";
    if (direct) return redactCurrentValueEcho(el, direct);
    if (el.labels && el.labels.length) {
      return redactCurrentValueEcho(el, Array.from(el.labels)
        .map((label) => safeRenderedText(label, 120))
        .filter(Boolean)
        .join(" "));
    }
    return "";
  }

  function safeRenderedText(root, limit) {
    let output = "";
    let visited = 0;

    function append(value) {
      if (!value || output.length >= limit) return;
      output += String(value).slice(0, limit - output.length);
    }

    function walk(node) {
      if (!node || output.length >= limit) return;
      if (++visited > AX_MAX_NODES) return;
      if (node.nodeType === Node.TEXT_NODE) {
        append(node.nodeValue || "");
        return;
      }
      if (!(node instanceof Element)) return;

      const tag = (node.tagName || "").toLowerCase();
      if (["script", "style", "noscript", "template"].includes(tag)) return;
      if (tag === "input" && (node.type || "").toLowerCase() === "hidden") return;

      const cs = node.ownerDocument && node.ownerDocument.defaultView
        ? node.ownerDocument.defaultView.getComputedStyle(node)
        : null;
      if (cs && (cs.display === "none" || cs.visibility === "hidden" || +cs.opacity === 0)) {
        return;
      }

      if (isSecretField(node)) {
        if (
          hasEditableValue(node) ||
          (node.textContent || "").trim()
        ) {
          append(" [redacted sensitive field] ");
        }
        return;
      }
      if (isEditableValueElement(node)) {
        if (hasEditableValue(node)) append(" [redacted input] ");
        return;
      }
      if (
        node instanceof HTMLInputElement &&
        BUTTON_INPUT_TYPES.has((node.type || "").toLowerCase())
      ) {
        append(node.getAttribute("aria-label") || node.type || "button");
        return;
      }

      const block = TEXT_BLOCK_TAGS.has(tag);
      if (block || tag === "br") append("\n");
      for (const child of node.childNodes) walk(child);
      if (block) append("\n");
    }

    walk(root);
    return output
      .split("\n")
      .map((line) => line.replace(/\s+/g, " ").trim())
      .filter(Boolean)
      .join("\n")
      .slice(0, limit);
  }

  function visible(el) {
    if (!el.isConnected) return false;
    const cs = el.ownerDocument && el.ownerDocument.defaultView
      ? el.ownerDocument.defaultView.getComputedStyle(el)
      : null;
    if (cs && (cs.display === "none" || cs.visibility === "hidden" || +cs.opacity === 0)) return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  }

  function summarise(el) {
    const tag = (el.tagName || "").toLowerCase();
    const text = safeRenderedText(el, 240);
    const secret = isSecretField(el);
    const attrs = {};
    for (const name of ["id", "name", "type", "role", "aria-label", "placeholder", "href", "autocomplete"]) {
      if (secret && (name === "aria-label" || name === "placeholder")) continue;
      const v = el.getAttribute && el.getAttribute(name);
      if (v) attrs[name] = redactCurrentValueEcho(el, v);
    }
    const r = el.getBoundingClientRect();
    return {
      ref: makeRef(el),
      tag,
      text,
      attrs,
      rect: { x: r.x | 0, y: r.y | 0, w: r.width | 0, h: r.height | 0 },
      visible: visible(el),
      secret,
      value_present: hasEditableValue(el),
    };
  }

  function axTree(root, depth, max, budget) {
    if (depth > max) return null;
    if (!(root instanceof Element)) return null;
    if (budget.nodes >= AX_MAX_NODES) { budget.truncated = true; return null; }
    if (budget.bytes >= AX_MAX_BYTES)  { budget.truncated = true; return null; }
    const tag = (root.tagName || "").toLowerCase();
    if (tag === "script" || tag === "style" || tag === "noscript" || tag === "template") return null;
    if (tag === "input" && (root.type || "").toLowerCase() === "hidden") return null;
    const secret = isSecretField(root);
    const role = root.getAttribute("role") || implicitRole(tag) || (secret ? "sensitive" : "");
    const name = secret
      ? ""
      : (
        explicitAccessibleName(root) ||
        (root.matches && root.matches("button,a")
          ? safeRenderedText(root, 120)
          : "") ||
        (root instanceof HTMLInputElement &&
        BUTTON_INPUT_TYPES.has((root.type || "").toLowerCase())
          ? (root.type || "button")
          : "")
      );
    const node = {
      role,
      tag,
      name: name ? name.replace(/\s+/g, " ").slice(0, 240) : "",
      ref: makeRef(root),
    };
    if (isEditableValueElement(root)) {
      node.secret = secret;
      node.value_present = hasEditableValue(root);
    }
    budget.nodes++;
    // Approximate byte cost — role/tag/name + JSON overhead. We don't
    // need exactness; we only need a hard ceiling.
    budget.bytes += (node.role || "").length + node.tag.length + node.name.length + node.ref.length + 32;
    if (secret) return node;
    if (root.children && root.children.length) {
      const kids = [];
      for (const c of root.children) {
        if (budget.nodes >= AX_MAX_NODES || budget.bytes >= AX_MAX_BYTES) {
          budget.truncated = true;
          break;
        }
        const n = axTree(c, depth + 1, max, budget);
        if (n) kids.push(n);
      }
      if (kids.length) node.children = kids;
    }
    if (!node.role && !node.name && !node.children) return null;
    return node;
  }

  function implicitRole(tag) {
    switch (tag) {
      case "a": return "link";
      case "button": return "button";
      case "input": return "textbox";
      case "select": return "combobox";
      case "textarea": return "textbox";
      case "form": return "form";
      case "nav": return "navigation";
      case "main": return "main";
      case "header": return "banner";
      case "footer": return "contentinfo";
      case "h1": case "h2": case "h3": case "h4": case "h5": case "h6": return "heading";
      case "img": return "image";
      default: return "";
    }
  }

  function linkEvidence(el) {
    if (!(el instanceof HTMLAnchorElement) || !el.isConnected || !visible(el)
      || el.hasAttribute("download") || el.closest("[inert], [aria-hidden='true'], [aria-disabled='true']")
      || (el.hasAttribute("role") && el.getAttribute("role") !== "link")
      || (el.getAttribute("target") && el.getAttribute("target").toLowerCase() !== "_self")) {
      return null;
    }
    const rect = el.getBoundingClientRect();
    const left = Math.max(0, rect.left);
    const right = Math.min(innerWidth, rect.right);
    const top = Math.max(0, rect.top);
    const bottom = Math.min(innerHeight, rect.bottom);
    if (left >= right || top >= bottom
      || !el.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2))) {
      return null;
    }
    let url;
    try {
      url = new URL(el.href);
    } catch {
      return null;
    }
    if (url.origin !== location.origin || !["http:", "https:"].includes(url.protocol)
      || url.username || url.password || url.href === location.href) {
      return null;
    }
    const label = (explicitAccessibleName(el) || safeRenderedText(el, 120))
      .replace(/\s+/g, " ").trim().slice(0, 120);
    return label ? { label, url: url.href } : null;
  }

  function linkSnapshot() {
    if (document.visibilityState !== "visible") throw new Error("target page is not visible");
    observedLinks.clear();
    const links = [];
    const source = location.href;
    const expires = performance.now() + LINK_REF_TTL_MS;
    const elements = document.links;
    for (let i = 0; i < Math.min(elements.length, 500) && links.length < MAX_LINKS; i++) {
      const el = elements[i];
      const evidence = linkEvidence(el);
      if (!evidence) continue;
      const ref = LINK_REF_PREFIX + nextRef++;
      observedLinks.set(ref, { el, source, expires, ...evidence });
      links.push({ ref, label: evidence.label });
    }
    return { kind: "links", links };
  }

  // ---------------------------------------------------------------------
  // Verb dispatch
  // ---------------------------------------------------------------------

  const VERBS = {
    query({ selector }) {
      let nodes;
      try {
        nodes = document.querySelectorAll(selector);
      } catch (e) {
        throw new Error(`invalid selector: ${e.message}`);
      }
      const out = [];
      const MAX = 50;
      for (let i = 0; i < nodes.length && i < MAX; i++) out.push(summarise(nodes[i]));
      return { matches: out, total: nodes.length, truncated: nodes.length > MAX };
    },

    click({ ref }) {
      const el = resolveRef(ref);
      if (!el) throw new Error(`stale ref: ${ref}`);
      el.scrollIntoView({ behavior: "instant", block: "center" });
      if (typeof el.click === "function") el.click();
      else el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      return { ref, clicked: true };
    },

    followLink({ ref }) {
      const previous = observedLinks.get(ref);
      observedLinks.clear();
      if (!previous || performance.now() >= previous.expires
        || document.visibilityState !== "visible" || location.href !== previous.source) {
        throw new Error("observed link is stale");
      }
      const current = linkEvidence(previous.el);
      if (current?.label !== previous.label || current?.url !== previous.url) {
        throw new Error("observed link changed before navigation");
      }
      // Navigate to the witnessed URL without running a DOM click handler.
      location.assign(previous.url);
      return { destination: previous.url };
    },

    fill({ ref, value, allow_secret }) {
      const el = resolveRef(ref);
      if (!el) throw new Error(`stale ref: ${ref}`);
      if (isSecretField(el) && !allow_secret) {
        throw new Error(
          "this field is detected as secret (password/cc/otp). " +
          "Use dom.fill_secret if you have approval."
        );
      }
      if ("value" in el) {
        const proto = Object.getPrototypeOf(el);
        const desc =
          Object.getOwnPropertyDescriptor(proto, "value") ||
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
        if (desc && desc.set) desc.set.call(el, value);
        else el.value = value;
      } else if (el.isContentEditable) {
        el.textContent = value;
      } else {
        throw new Error("element is not fillable");
      }
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return { ref, filled: true };
    },

    snapshot({ snapshot_kind }) {
      if (snapshot_kind === "links") return linkSnapshot();
      if (snapshot_kind === "text") {
        return {
          kind: "text",
          title: document.title || "",
          url: location.href,
          text: document.body ? safeRenderedText(document.body, 50000) : "",
          selection: String(getSelection() || "").trim().slice(0, 4000),
        };
      }
      const budget = { nodes: 0, bytes: 0, truncated: false };
      const tree = axTree(document.body || document.documentElement, 0, 24, budget);
      return {
        kind: "ax",
        title: document.title || "",
        url: location.href,
        tree,
        truncated: budget.truncated,
        node_count: budget.nodes,
      };
    },

    smartClick({ target }) {
      const needle = String(target || "").trim();
      if (!needle) throw new Error("click target is required");
      let el = needle.startsWith("doc#") ? resolveRef(needle) : null;
      if (!el) {
        try { el = document.querySelector(needle); } catch (_) { el = null; }
      }
      if (!el) {
        const lower = needle.toLowerCase();
        const candidates = document.querySelectorAll(
          "a, button, [role='button'], [role='link'], input[type='submit'], input[type='button'], summary"
        );
        for (const node of candidates) {
          if (!visible(node)) continue;
          const label = (explicitAccessibleName(node) || safeRenderedText(node, 160)).toLowerCase();
          if (label === lower || (label && label.includes(lower))) {
            el = node;
            break;
          }
        }
      }
      if (!el) throw new Error(`element not found: ${needle}`);
      el.scrollIntoView({ behavior: "instant", block: "center" });
      if (typeof el.click === "function") el.click();
      else el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      return { clicked: true, tag: (el.tagName || "").toLowerCase(), text: safeRenderedText(el, 120) };
    },

    smartFill({ target, value }) {
      const needle = String(target || "").trim();
      if (!needle) throw new Error("fill target is required");
      let el = needle.startsWith("doc#") ? resolveRef(needle) : null;
      if (!el) {
        try { el = document.querySelector(needle); } catch (_) { el = null; }
      }
      if (!el) {
        const lower = needle.toLowerCase();
        const candidates = document.querySelectorAll("input, textarea, select, [contenteditable='true']");
        for (const node of candidates) {
          if (!visible(node)) continue;
          const label = [
            explicitAccessibleName(node),
            node.getAttribute("name"),
            node.getAttribute("id"),
            node.getAttribute("placeholder"),
          ].filter(Boolean).join(" ").toLowerCase();
          if (label.includes(lower)) {
            el = node;
            break;
          }
        }
      }
      if (!el) throw new Error(`input element not found: ${needle}`);
      if (isSecretField(el)) {
        throw new Error("refusing to fill a secret/password field automatically");
      }
      const textValue = String(value ?? "");
      if ("value" in el) {
        const proto = Object.getPrototypeOf(el);
        const desc =
          Object.getOwnPropertyDescriptor(proto, "value") ||
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
        if (desc && desc.set) desc.set.call(el, textValue);
        else el.value = textValue;
      } else if (el.isContentEditable) {
        el.textContent = textValue;
      } else {
        throw new Error("element is not fillable");
      }
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return { filled: true, target: needle };
    },

    pressKey({ target, key }) {
      const name = String(key || "Enter");
      let el = document.activeElement || document.body;
      const needle = String(target || "").trim();
      if (needle) {
        el = needle.startsWith("doc#") ? resolveRef(needle) : null;
        if (!el) {
          try { el = document.querySelector(needle); } catch (_) { el = null; }
        }
        if (!el) throw new Error(`element not found: ${needle}`);
        el.focus?.();
      }
      const init = { key: name, code: name.length === 1 ? `Key${name.toUpperCase()}` : name,
        keyCode: name === "Enter" ? 13 : 0, which: name === "Enter" ? 13 : 0, bubbles: true, cancelable: true };
      const down = el.dispatchEvent(new KeyboardEvent("keydown", init));
      el.dispatchEvent(new KeyboardEvent("keypress", init));
      el.dispatchEvent(new KeyboardEvent("keyup", init));
      if (name === "Enter" && down && el.form) {
        if (typeof el.form.requestSubmit === "function") el.form.requestSubmit();
        else el.form.submit();
      }
      return { pressed: name, tag: (el.tagName || "").toLowerCase() };
    },

    selectOption({ target, option }) {
      const needle = String(target || "").trim();
      let el = needle.startsWith("doc#") ? resolveRef(needle) : null;
      if (!el) {
        try { el = document.querySelector(needle); } catch (_) { el = null; }
      }
      if (!el) {
        const lower = needle.toLowerCase();
        el = [...document.querySelectorAll("select")].find((node) => [
          explicitAccessibleName(node), node.getAttribute("name"), node.getAttribute("id"),
        ].filter(Boolean).join(" ").toLowerCase().includes(lower));
      }
      if (!el || el.tagName !== "SELECT") throw new Error(`select element not found: ${needle}`);
      const want = String(option ?? "").trim().toLowerCase();
      const opt = [...el.options].find((o) => o.value.toLowerCase() === want || o.text.trim().toLowerCase() === want)
        || [...el.options].find((o) => o.text.toLowerCase().includes(want));
      if (!opt) throw new Error(`option not found: ${option}`);
      el.value = opt.value;
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return { selected: opt.value, text: opt.text.trim() };
    },

    scroll({ direction }) {
      const dir = String(direction || "down").toLowerCase();
      if (dir === "top") window.scrollTo({ top: 0, behavior: "smooth" });
      else if (dir === "bottom") window.scrollTo({ top: document.documentElement.scrollHeight, behavior: "smooth" });
      else if (dir === "up") window.scrollBy({ top: -Math.round(window.innerHeight * 0.75), behavior: "smooth" });
      else window.scrollBy({ top: Math.round(window.innerHeight * 0.75), behavior: "smooth" });
      return { scrolled: dir, scrollY: Math.round(window.scrollY) };
    },
  };

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (!msg || !msg.yuos_agent || !msg.kind) return false;
    const handler = VERBS[msg.kind];
    if (!handler) {
      sendResponse({ error: `unknown content verb: ${msg.kind}` });
      return false;
    }
    try {
      requireExpectedOrigin(msg.expected_origin);
      const result = handler(msg);
      sendResponse({ result });
    } catch (e) {
      sendResponse({ error: e && e.message ? e.message : String(e) });
    }
    return false;
  });

  // -------------------------------------------------------------------------
  // Yu OS Password Manager — Autofill dropdown + Save/Update prompt
  // Isolated in closed Shadow DOM so page JS/CSS cannot read or break it.
  // -------------------------------------------------------------------------
  (() => {
    const proto = window.location.protocol;
    if (proto !== "http:" && proto !== "https:") return;

    let cachedMatches = null;
    let cachedAt = 0;
    let dropdownHost = null;
    let activeInput = null;
    let saveBannerHost = null;
    let lastStagedSig = "";
    let lastStagedAt = 0;

    function sendPw(payload) {
      return new Promise((resolve) => {
        try {
          chrome.runtime.sendMessage(payload, (resp) => {
            if (chrome.runtime.lastError || !resp || !resp.ok) {
              resolve(null);
            } else {
              resolve(resp.result);
            }
          });
        } catch (_) {
          resolve(null);
        }
      });
    }

    function setNativeValue(input, value) {
      const desc =
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value") ||
        Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), "value");
      if (desc && desc.set) desc.set.call(input, value);
      else input.value = value;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
    }

    function isVisibleInput(el) {
      if (!(el instanceof HTMLInputElement)) return false;
      if (el.disabled || el.readOnly) return false;
      const rect = el.getBoundingClientRect();
      if (rect.width < 20 || rect.height < 12) return false;
      const style = window.getComputedStyle(el);
      return style.visibility !== "hidden" && style.display !== "none";
    }

    function isPasswordInput(el) {
      return isVisibleInput(el) && (el.type || "").toLowerCase() === "password";
    }

    function isUsernameCandidate(el) {
      if (!isVisibleInput(el)) return false;
      const type = (el.type || "text").toLowerCase();
      if (!["text", "email", "tel", ""].includes(type)) return false;
      const ac = (el.getAttribute("autocomplete") || "").toLowerCase();
      if (ac.includes("one-time-code") || ac.includes("off") && /search|query/i.test(el.name || "")) {
        return false;
      }
      const role = (el.getAttribute("role") || "").toLowerCase();
      if (role === "searchbox") return false;
      return true;
    }

    function loginScopeFor(el) {
      return el.form || el.closest("form, [role='dialog'], main, section") || document.body;
    }

    function findPasswordInputNear(el) {
      if (isPasswordInput(el)) return el;
      const scope = loginScopeFor(el);
      if (!scope) return null;
      const pwds = Array.from(scope.querySelectorAll('input[type="password"]')).filter(isVisibleInput);
      return pwds.length > 0 ? pwds[0] : null;
    }

    function findUsernameInputNear(pwInput) {
      const scope = loginScopeFor(pwInput);
      if (!scope) return null;
      const inputs = Array.from(scope.querySelectorAll("input")).filter(isVisibleInput);
      const pwIdx = inputs.indexOf(pwInput);
      const before = pwIdx > 0 ? inputs.slice(0, pwIdx) : inputs;
      const preferred = before.filter((inp) => {
        if (!isUsernameCandidate(inp)) return false;
        const hint = `${inp.type} ${inp.name} ${inp.id} ${inp.autocomplete} ${inp.placeholder}`.toLowerCase();
        return /user|email|mail|login|account|phone|id/.test(hint);
      });
      if (preferred.length > 0) return preferred[preferred.length - 1];
      const fallback = before.filter(isUsernameCandidate);
      return fallback.length > 0 ? fallback[fallback.length - 1] : null;
    }

    function removeDropdown() {
      if (dropdownHost) {
        dropdownHost.remove();
        dropdownHost = null;
      }
      activeInput = null;
    }

    async function fetchMatches(force = false) {
      const now = Date.now();
      if (!force && cachedMatches !== null && now - cachedAt < 5000) {
        return cachedMatches;
      }
      const res = await sendPw({ yuos_passwords: "match" });
      cachedMatches = Array.isArray(res?.matches) ? res.matches : [];
      cachedAt = Date.now();
      return cachedMatches;
    }

    async function showAutofillFor(input) {
      const pwInput = findPasswordInputNear(input);
      if (!pwInput) return;
      const isTarget =
        input === pwInput ||
        (isUsernameCandidate(input) && findUsernameInputNear(pwInput) === input);
      if (!isTarget) return;

      const matches = await fetchMatches();
      if (!matches.length) return;
      if (document.activeElement !== input) return;

      removeDropdown();
      activeInput = input;

      const rect = input.getBoundingClientRect();
      const host = document.createElement("div");
      host.style.cssText = [
        "position:fixed",
        `left:${Math.max(8, Math.min(rect.left, window.innerWidth - 280))}px`,
        `top:${Math.min(rect.bottom + 4, window.innerHeight - 160)}px`,
        `min-width:${Math.max(240, Math.min(rect.width, 360))}px`,
        "max-width:360px",
        "z-index:2147483647",
      ].join(";");

      const shadow = host.attachShadow({ mode: "closed" });
      const style = document.createElement("style");
      style.textContent = `
        :host { all: initial; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif; }
        .menu {
          background: #ffffff; color: #18181b; border: 1px solid rgba(0,0,0,0.12);
          border-radius: 10px; box-shadow: 0 10px 30px rgba(0,0,0,0.16);
          padding: 4px; overflow: hidden;
        }
        @media (prefers-color-scheme: dark) {
          .menu { background: #1f2024; color: #f4f4f5; border-color: rgba(255,255,255,0.14); }
          .item:hover { background: rgba(255,255,255,0.08); }
          .sub { color: #a1a1aa; }
        }
        .item {
          display: flex; align-items: center; gap: 10px; width: 100%;
          border: none; background: transparent; color: inherit; cursor: pointer;
          padding: 8px 10px; border-radius: 7px; text-align: left; font: inherit;
        }
        .item:hover { background: rgba(0,0,0,0.06); }
        .icon {
          width: 24px; height: 24px; border-radius: 6px; flex: 0 0 24px;
          background: rgba(59,130,246,0.14); color: #2563eb;
          display: flex; align-items: center; justify-content: center; font-size: 13px;
        }
        .meta { min-width: 0; flex: 1; }
        .user { font-size: 13px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .sub { font-size: 11px; color: #71717a; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      `;
      const menu = document.createElement("div");
      menu.className = "menu";

      for (const item of matches) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "item";
        const icon = document.createElement("span");
        icon.className = "icon";
        icon.textContent = "🔑";
        const meta = document.createElement("span");
        meta.className = "meta";
        const userEl = document.createElement("div");
        userEl.className = "user";
        userEl.textContent = item.username || item.title || item.name;
        const subEl = document.createElement("div");
        subEl.className = "sub";
        subEl.textContent = item.title || item.origin || window.location.hostname;
        meta.append(userEl, subEl);
        btn.append(icon, meta);
        btn.addEventListener("mousedown", (ev) => {
          ev.preventDefault();
          ev.stopPropagation();
          void (async () => {
            const filled = await sendPw({ yuos_passwords: "fill", name: item.name });
            if (filled) {
              const userInput = findUsernameInputNear(pwInput);
              if (userInput && filled.username) setNativeValue(userInput, filled.username);
              if (filled.password) setNativeValue(pwInput, filled.password);
            }
            removeDropdown();
          })();
        });
        menu.appendChild(btn);
      }

      shadow.append(style, menu);
      document.documentElement.appendChild(host);
      dropdownHost = host;
    }

    function removeSaveBanner() {
      if (saveBannerHost) {
        saveBannerHost.remove();
        saveBannerHost = null;
      }
    }

    function showSaveBanner(pending) {
      if (!pending) return;
      removeSaveBanner();

      const host = document.createElement("div");
      host.style.cssText = "position:fixed;top:14px;right:14px;z-index:2147483647;width:300px;";
      const shadow = host.attachShadow({ mode: "closed" });
      const style = document.createElement("style");
      style.textContent = `
        :host { all: initial; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif; }
        .card {
          background: #ffffff; color: #18181b; border: 1px solid rgba(0,0,0,0.12);
          border-radius: 12px; box-shadow: 0 12px 34px rgba(0,0,0,0.18);
          padding: 14px; display: flex; flex-direction: column; gap: 10px;
        }
        @media (prefers-color-scheme: dark) {
          .card { background: #1f2024; color: #f4f4f5; border-color: rgba(255,255,255,0.14); }
          .host { color: #a1a1aa; }
          input { background: #2a2b30; color: #f4f4f5; border-color: rgba(255,255,255,0.16); }
          .secondary { background: #2a2b30; color: #e4e4e7; }
        }
        .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
        .title { font-size: 13.5px; font-weight: 600; }
        .host { font-size: 11.5px; color: #71717a; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        input {
          width: 100%; box-sizing: border-box; padding: 7px 9px; font-size: 12.5px;
          border: 1px solid rgba(0,0,0,0.16); border-radius: 7px; outline: none;
          background: #fafafa; color: inherit;
        }
        input:focus { border-color: #2563eb; }
        .actions { display: flex; justify-content: flex-end; gap: 8px; }
        button {
          border: none; border-radius: 7px; padding: 6px 13px; font-size: 12.5px;
          font-weight: 500; cursor: pointer;
        }
        .primary { background: #2563eb; color: #ffffff; }
        .primary:hover { background: #1d4ed8; }
        .secondary { background: #f4f4f5; color: #27272a; }
        .secondary:hover { opacity: 0.9; }
      `;

      const card = document.createElement("div");
      card.className = "card";
      const head = document.createElement("div");
      head.className = "head";
      const title = document.createElement("div");
      title.className = "title";
      title.textContent = pending.exists ? "更新密码？" : "保存密码？";
      const site = document.createElement("div");
      site.className = "host";
      site.textContent = pending.host || pending.origin;
      head.append(title, site);

      const userField = document.createElement("input");
      userField.type = "text";
      userField.placeholder = "用户名 / 邮箱";
      userField.value = pending.username || "";

      const actions = document.createElement("div");
      actions.className = "actions";
      const dismissBtn = document.createElement("button");
      dismissBtn.type = "button";
      dismissBtn.className = "secondary";
      dismissBtn.textContent = "暂不";
      const saveBtn = document.createElement("button");
      saveBtn.type = "button";
      saveBtn.className = "primary";
      saveBtn.textContent = pending.exists ? "更新" : "保存";

      dismissBtn.addEventListener("click", () => {
        void sendPw({ yuos_passwords: "dismiss_pending" });
        removeSaveBanner();
      });
      saveBtn.addEventListener("click", () => {
        saveBtn.disabled = true;
        saveBtn.textContent = "保存中…";
        void (async () => {
          const saved = await sendPw({
            yuos_passwords: "commit_pending",
            username: userField.value,
          });
          if (saved) {
            cachedMatches = null;
            saveBtn.textContent = "已保存";
            setTimeout(removeSaveBanner, 800);
          } else {
            saveBtn.disabled = false;
            saveBtn.textContent = "重试";
          }
        })();
      });

      actions.append(dismissBtn, saveBtn);
      card.append(head, userField, actions);
      shadow.append(style, card);
      document.documentElement.appendChild(host);
      saveBannerHost = host;
    }

    function captureLoginFromScope(scopeEl) {
      const root = scopeEl || document.body;
      if (!root) return;
      const pwds = Array.from(root.querySelectorAll('input[type="password"]')).filter(
        (el) => isVisibleInput(el) && el.value.length > 0
      );
      if (!pwds.length) return;
      const pwInput = pwds[pwds.length - 1];
      const password = pwInput.value;
      const userInput = findUsernameInputNear(pwInput);
      const username = userInput ? userInput.value.trim() : "";
      const sig = `${username}\0${password.length}`;
      const now = Date.now();
      if (sig === lastStagedSig && now - lastStagedAt < 1500) return;
      lastStagedSig = sig;
      lastStagedAt = now;

      void sendPw({
        yuos_passwords: "stage_save",
        username,
        password,
        title: document.title || window.location.hostname,
      }).then((res) => {
        if (res && res.prompt) {
          showSaveBanner(res);
        }
      });
    }

    document.addEventListener(
      "focusin",
      (ev) => {
        if (ev.target instanceof HTMLInputElement) {
          void showAutofillFor(ev.target);
        }
      },
      true
    );

    document.addEventListener(
      "mousedown",
      (ev) => {
        if (dropdownHost && ev.target !== activeInput && ev.target !== dropdownHost) {
          removeDropdown();
        }
      },
      true
    );

    document.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") removeDropdown();
      if (ev.key === "Enter" && ev.target instanceof HTMLInputElement && isPasswordInput(ev.target)) {
        captureLoginFromScope(loginScopeFor(ev.target));
      }
    });

    document.addEventListener(
      "submit",
      (ev) => {
        if (ev.target instanceof Element) captureLoginFromScope(ev.target);
      },
      true
    );

    document.addEventListener(
      "click",
      (ev) => {
        const btn = ev.target instanceof Element
          ? ev.target.closest('button, input[type="submit"], [role="button"]')
          : null;
        if (!btn) return;
        const scope = btn.form || btn.closest("form, [role='dialog'], main, section");
        if (scope && scope.querySelector('input[type="password"]')) {
          captureLoginFromScope(scope);
        }
      },
      true
    );

    void sendPw({ yuos_passwords: "get_pending" }).then((res) => {
      if (res && res.pending) showSaveBanner(res.pending);
    });
  })();
})();
